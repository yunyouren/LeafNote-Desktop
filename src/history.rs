//! Recovery files are separate from the primary save and its pending/backup files.
use super::{storage, Note};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SNAPSHOT_INTERVAL_MS: u64 = 30 * 60 * 1_000;
const MAX_SNAPSHOTS: usize = 12;
pub(super) const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Trash,
    Snapshot,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub seconds: u64,
    kind: Kind,
    milliseconds: u64,
    sequence: u16,
}

impl Entry {
    fn file(&self, notes_path: &Path) -> PathBuf {
        directory(notes_path, self.kind).join(format!(
            "{:020}-{:04}.json",
            self.milliseconds, self.sequence
        ))
    }

    fn from_name(kind: Kind, name: &str) -> Option<Self> {
        let (time, sequence) = name.strip_suffix(".json")?.split_once('-')?;
        if time.len() != 20
            || sequence.len() != 4
            || !time.bytes().all(|digit| digit.is_ascii_digit())
            || !sequence.bytes().all(|digit| digit.is_ascii_digit())
        {
            return None;
        }
        let milliseconds = time.parse::<u64>().ok()?;
        Some(Self {
            seconds: milliseconds / 1_000,
            kind,
            milliseconds,
            sequence: sequence.parse().ok()?,
        })
    }
}

fn directory(notes_path: &Path, kind: Kind) -> PathBuf {
    notes_path.with_extension(match kind {
        Kind::Trash => "trash",
        Kind::Snapshot => "history",
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn list(notes_path: &Path, kind: Kind) -> io::Result<Vec<Entry>> {
    let files = match fs::read_dir(directory(notes_path, kind)) {
        Ok(files) => files,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut entries = Vec::new();
    for file in files {
        let file = file?;
        if file.file_type()?.is_file() {
            if let Some(entry) = Entry::from_name(kind, &file.file_name().to_string_lossy()) {
                entries.push(entry);
            }
        }
    }
    entries.sort_unstable_by_key(|entry| std::cmp::Reverse((entry.milliseconds, entry.sequence)));
    Ok(entries)
}

fn decode(data: &[u8]) -> io::Result<Vec<Note>> {
    let notes: Vec<Note> = serde_json::from_slice(data)?;
    if !storage::valid(&notes) {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(notes)
}

pub fn read(notes_path: &Path, entry: &Entry) -> io::Result<Vec<Note>> {
    let notes = decode(&fs::read(entry.file(notes_path))?)?;
    if entry.kind == Kind::Trash && notes.len() != 1 {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(notes)
}

pub fn read_export(path: &Path) -> io::Result<Vec<Note>> {
    let mut file = File::open(path)?.take(MAX_IMPORT_BYTES + 1);
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    if data.len() as u64 > MAX_IMPORT_BYTES {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "备份文件超过 64 MiB",
        ));
    }
    // On valid JSON, an embedded NUL can only be encoded by this escape.
    // Skip escaped backslashes so literal text such as "\\u0000" is preserved.
    let mut bytes = data.iter();
    while let Some(byte) = bytes.next() {
        if *byte == b'\\' && bytes.next() == Some(&b'u') && bytes.as_slice().starts_with(b"0000") {
            return Err(io::Error::new(ErrorKind::InvalidData, "备份包含 NUL 字符"));
        }
    }
    decode(&data)
}

pub fn remove_trash(notes_path: &Path, entry: &Entry) -> io::Result<()> {
    if entry.kind != Kind::Trash {
        return Err(ErrorKind::InvalidInput.into());
    }
    fs::remove_file(entry.file(notes_path))
}

fn commit(notes_path: &Path, kind: Kind, milliseconds: u64, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory(notes_path, kind))?;
    for sequence in 0..10_000 {
        let entry = Entry {
            seconds: milliseconds / 1_000,
            kind,
            milliseconds,
            sequence,
        };
        let target = entry.file(notes_path);
        let scratch = target.with_added_extension("writing");
        let mut file = match File::create_new(&scratch) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = (|| {
            // The scratch file reserves this name until rename completes.
            if target.try_exists()? {
                return Err(ErrorKind::AlreadyExists.into());
            }
            file.write_all(data)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&scratch, &target)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(scratch);
            if e.kind() == ErrorKind::AlreadyExists {
                continue;
            }
            return Err(e);
        }
        return Ok(());
    }
    Err(ErrorKind::AlreadyExists.into())
}

pub fn trash(notes_path: &Path, note: &Note) -> io::Result<()> {
    let notes = std::slice::from_ref(note);
    if !storage::valid(notes) {
        return Err(ErrorKind::InvalidData.into());
    }
    commit(notes_path, Kind::Trash, now(), &serde_json::to_vec(notes)?)
}

fn snapshot_at(notes_path: &Path, data: &[u8], milliseconds: u64) -> io::Result<()> {
    let entries = list(notes_path, Kind::Snapshot)?;
    if entries.first().is_some_and(|latest| {
        milliseconds.saturating_sub(latest.milliseconds) < SNAPSHOT_INTERVAL_MS
    }) {
        return Ok(());
    }
    // If an earlier cleanup failed, avoid accumulating more files.
    for old in entries.iter().skip(MAX_SNAPSHOTS) {
        fs::remove_file(old.file(notes_path))?;
    }
    commit(notes_path, Kind::Snapshot, milliseconds, data)?;
    if let Some(old) = entries.get(MAX_SNAPSHOTS - 1) {
        fs::remove_file(old.file(notes_path))?;
    }
    Ok(())
}

pub(super) fn snapshot(notes_path: &Path, data: &[u8]) {
    // History is optional; the primary file has already been committed.
    let _ = snapshot_at(notes_path, data, now());
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &[u8] = br#"[{"x":40,"y":50,"width":400,"height":300,"text":"synthetic","title":"Example","top":true,"fold":false,"color":2,"alpha":240,"font":16}]"#;

    fn sandbox(test: impl FnOnce(&Path)) {
        let root = std::env::temp_dir().join(format!(
            "LeafNote-history-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&root).unwrap();
        test(&root.join("notes.json"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trash_round_trips_complete_notes_and_removes_only_selected_entry() {
        sandbox(|path| {
            assert!(list(path, Kind::Trash).unwrap().is_empty());
            assert!(!directory(path, Kind::Trash).exists());
            let mut sample: serde_json::Value = serde_json::from_slice(DATA).unwrap();
            sample[0]["pages"] = serde_json::json!([{
                "form": {
                    "version": 1,
                    "name": "Example layout",
                    "root": {"type": "cell", "title": "Section", "kind": "text"}
                },
                "texts": ["Section body"]
            }]);
            sample[0]["style"] = serde_json::json!({"opacity": 84});
            let mut notes = decode(&serde_json::to_vec(&sample).unwrap()).unwrap();
            trash(path, &notes[0]).unwrap();
            notes[0].text.push_str(" revised");
            trash(path, &notes[0]).unwrap();
            let entries = list(path, Kind::Trash).unwrap();
            assert_eq!(entries.len(), 2);
            assert_eq!(
                serde_json::to_value(read(path, &entries[0]).unwrap()).unwrap(),
                serde_json::to_value(notes).unwrap()
            );
            remove_trash(path, &entries[0]).unwrap();
            assert_eq!(read(path, &entries[1]).unwrap()[0].text, "synthetic");
            assert_eq!(list(path, Kind::Trash).unwrap().len(), 1);
        });
    }

    #[test]
    fn snapshots_are_rate_limited_and_keep_only_recent_versions() {
        sandbox(|path| {
            snapshot_at(path, DATA, 1_000).unwrap();
            snapshot_at(path, DATA, SNAPSHOT_INTERVAL_MS).unwrap();
            assert_eq!(list(path, Kind::Snapshot).unwrap().len(), 1);
            for offset in 1..=MAX_SNAPSHOTS as u64 {
                snapshot_at(path, DATA, 1_000 + offset * SNAPSHOT_INTERVAL_MS).unwrap();
            }
            let entries = list(path, Kind::Snapshot).unwrap();
            assert_eq!(entries.len(), MAX_SNAPSHOTS);
            assert_eq!(
                entries.last().unwrap().seconds,
                1 + SNAPSHOT_INTERVAL_MS / 1_000
            );
            assert_eq!(read(path, &entries[0]).unwrap()[0].title, "Example");
            assert!(remove_trash(path, &entries[0]).is_err());
        });
    }

    #[test]
    fn incomplete_and_invalid_files_are_never_restorable() {
        sandbox(|path| {
            commit(path, Kind::Trash, 1_000, b"[]").unwrap();
            let entries = list(path, Kind::Trash).unwrap();
            fs::write(entries[0].file(path).with_added_extension("writing"), DATA).unwrap();
            assert_eq!(list(path, Kind::Trash).unwrap().len(), 1);
            assert!(read(path, &entries[0]).is_err());

            let mut notes = decode(DATA).unwrap();
            notes[0].active = 1;
            assert!(trash(path, &notes[0]).is_err());
            fs::write(path, serde_json::to_vec(&notes).unwrap()).unwrap();
            assert!(read_export(path).is_err());
            fs::write(path, DATA).unwrap();
            assert_eq!(read_export(path).unwrap()[0].text, "synthetic");
        });
    }

    #[test]
    fn snapshot_write_failure_does_not_fail_primary_save() {
        sandbox(|path| {
            let history = directory(path, Kind::Snapshot);
            fs::write(&history, b"blocked").unwrap();
            let notes = decode(DATA).unwrap();
            storage::save(path, &notes).unwrap();
            assert_eq!(read_export(path).unwrap()[0].text, "synthetic");
            assert_eq!(fs::read(&history).unwrap(), b"blocked");
        });
    }

    #[test]
    fn imports_reject_nul_without_rejecting_literal_escape_text() {
        sandbox(|path| {
            let mut notes = decode(DATA).unwrap();
            notes[0].text = "contains\0NUL".into();
            fs::write(path, serde_json::to_vec(&notes).unwrap()).unwrap();
            assert!(read_export(path).is_err());

            notes[0].text = r"literal \u0000".into();
            fs::write(path, serde_json::to_vec(&notes).unwrap()).unwrap();
            assert_eq!(read_export(path).unwrap()[0].text, notes[0].text);
        });
    }
}
