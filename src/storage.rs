//! All files live beside notes.json. Never rotate unvalidated data into the backup.
use super::Note;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) fn valid(notes: &[Note]) -> bool {
    notes.iter().all(|n| {
        super::workspace::valid(&n.group)
            && n.active <= n.pages.len()
            && n.pages.iter().all(|p| p.valid())
    })
}

fn decode(data: &[u8]) -> Option<Vec<Note>> {
    serde_json::from_slice::<Vec<Note>>(data)
        .ok()
        .filter(|v| valid(v))
}

fn write(mut file: File, data: &[u8]) -> io::Result<()> {
    file.write_all(data)?;
    file.sync_all()
}

fn archive(path: &Path, data: &[u8]) -> io::Result<()> {
    for i in 1..=10000 {
        match File::create_new(path.with_extension(format!("saved-{i}"))) {
            Ok(f) => return write(f, data),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

// Only a complete, flushed file becomes a recovery candidate.
pub(super) fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let scratch = path.with_added_extension("writing");
    write(File::create(&scratch)?, data)?;
    fs::rename(scratch, path)
}

// A rejected settings change must never be offered as a recovery snapshot.
// This scratch file belongs exclusively to this attempt, even for theme exports.
pub(super) fn publish(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let scratch = path.with_added_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let f = File::create_new(&scratch)?;
    let result = write(f, data).and_then(|_| fs::rename(&scratch, path));
    if result.is_err() {
        let _ = fs::remove_file(scratch);
    }
    result
}

pub(super) fn commit_settings(path: &Path, notes: &[Note]) -> io::Result<()> {
    if !valid(notes) {
        return Err(ErrorKind::InvalidData.into());
    }
    let old = fs::read(path)?;
    if decode(&old).is_none() {
        return Err(ErrorKind::InvalidData.into());
    }
    let data = serde_json::to_vec(notes)?;
    if data == old {
        return Ok(());
    }
    replace(&path.with_extension("bak"), &old)?;
    publish(path, &data)?;
    super::history::snapshot(path, &data);
    Ok(())
}

pub fn save(path: &Path, notes: &[Note]) -> io::Result<()> {
    if !valid(notes) {
        return Err(ErrorKind::InvalidData.into());
    }
    let data = serde_json::to_vec(notes)?;
    let pending = path.with_extension("pending");
    let previous = read(path).inspect_err(|_| {
        // Even an exclusively locked primary should not prevent crash recovery.
        let _ = replace(&pending, &data);
    })?;
    let backup = path.with_extension("bak");
    if previous.as_deref() == Some(&data) {
        // A failed save may have been undone in the editor.
        if pending.try_exists()? {
            fs::remove_file(pending)?;
        }
        if !backup.try_exists()? {
            replace(&backup, &data)?;
        }
        return Ok(());
    }
    replace(&pending, &data)?;
    if let Some(old) = previous {
        if decode(&old).is_none() {
            return Err(ErrorKind::InvalidData.into());
        }
        replace(&backup, &old)?;
    } else if !backup.try_exists()? {
        replace(&backup, &data)?;
    }
    fs::rename(pending, path)?;
    if !notes.is_empty() {
        super::history::snapshot(path, &data);
    }
    Ok(())
}

pub enum Choice {
    Restore,
    Keep,
    Cancel,
}

pub struct Loaded {
    pub notes: Vec<Note>,
    pub migrate: bool,
}

pub fn load(
    path: &Path,
    legacy: &Path,
    ask: impl Fn(&str, bool) -> Choice,
) -> io::Result<Option<Loaded>> {
    let current = read(path)?;
    let mut notes = current.as_deref().and_then(decode);
    let pending = path.with_extension("pending");
    if let Some(data) = read(&pending)? {
        if current.as_ref() == Some(&data) && notes.is_some() {
            fs::remove_file(&pending)?;
        } else if let Some(candidate) = decode(&data) {
            let question = format!(
                "发现上次未完成保存的 {} 张便签。是否恢复这份记录？",
                candidate.len()
            );
            let offer_backup = notes.is_none()
                && read(&path.with_extension("bak"))?
                    .as_deref()
                    .and_then(decode)
                    .is_some();
            let question = if offer_backup {
                format!("{question}选择“否”可继续查看上一份备份。")
            } else if notes.is_some() {
                format!("{question}选择“否”保留当前便签，另存未完成的记录。")
            } else {
                question
            };
            match ask(&question, notes.is_some() || offer_backup) {
                Choice::Restore => {
                    if let Some(old) = &current {
                        archive(path, old)?;
                    }
                    fs::rename(&pending, path)?;
                    notes = Some(candidate);
                }
                Choice::Keep if offer_backup => (),
                Choice::Keep if notes.is_some() => {
                    archive(path, &data)?;
                    fs::remove_file(&pending)?;
                }
                _ => return Ok(None),
            }
        } else if notes.is_some() {
            archive(path, &data)?;
            fs::remove_file(&pending)?;
        }
    }
    if let Some(notes) = notes {
        return Ok(Some(Loaded {
            notes,
            migrate: false,
        }));
    }
    if let Some(data) = read(&path.with_extension("bak"))? {
        let notes = decode(&data).ok_or(ErrorKind::InvalidData)?;
        let question = format!(
            "主文件缺失或损坏。是否恢复上一次备份中的 {} 张便签？恢复后可能缺少最近的编辑。",
            notes.len()
        );
        if !matches!(ask(&question, false), Choice::Restore) {
            return Ok(None);
        }
        if let Some(old) = current {
            archive(path, &old)?;
        }
        if let Some(other) = read(&pending)? {
            archive(path, &other)?;
            fs::remove_file(pending)?;
        }
        replace(path, &data)?;
        return Ok(Some(Loaded {
            notes,
            migrate: false,
        }));
    }
    if current.is_some() || pending.try_exists()? {
        return Err(ErrorKind::InvalidData.into());
    }
    match read(legacy)? {
        Some(data) => Ok(Some(Loaded {
            notes: decode(&data).ok_or(ErrorKind::InvalidData)?,
            migrate: true,
        })),
        None => Ok(Some(Loaded {
            notes: vec![],
            migrate: false,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_settings_never_become_recovery_candidates() {
        use std::os::windows::fs::OpenOptionsExt;
        sandbox(|path, _| {
            fs::write(path, OLD).unwrap();
            let mut notes = decode(OLD).unwrap();
            notes[0].font = 24;
            let lock = File::options().read(true).share_mode(1).open(path).unwrap();
            assert!(commit_settings(path, &notes).is_err());
            assert_eq!(fs::read(path).unwrap(), OLD);
            assert!(!path.with_extension("pending").exists());
            assert!(!fs::read_dir(path.parent().unwrap())
                .unwrap()
                .flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "tmp")));
            drop(lock);
            commit_settings(path, &notes).unwrap();
            assert_eq!(decode(&fs::read(path).unwrap()).unwrap()[0].font, 24);
            assert_eq!(fs::read(path.with_extension("bak")).unwrap(), OLD);
        });
    }

    const OLD: &[u8] = br#"[{"x":40,"y":50,"width":400,"height":300,"text":"legacy","top":false,"fold":false,"color":2,"alpha":255,"font":16}]"#;
    fn sandbox(test: impl FnOnce(&Path, &Path)) {
        let root = std::env::temp_dir().join(format!(
            "LeafNote-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&root).unwrap();
        test(&root.join("notes.json"), &root.join("old.json"));
        for file in fs::read_dir(&root).unwrap() {
            let file = file.unwrap();
            if file.file_type().unwrap().is_dir() {
                fs::remove_dir_all(file.path()).unwrap();
            } else {
                fs::remove_file(file.path()).unwrap();
            }
        }
        fs::remove_dir(root).unwrap();
    }
    fn unexpected(_: &str, _: bool) -> Choice {
        panic!("unexpected prompt")
    }

    #[test]
    fn upgrade_keeps_original_and_seeds_backup() {
        sandbox(|p, old| {
            fs::write(old, OLD).unwrap();
            let first = load(p, old, unexpected).unwrap().unwrap();
            assert!(first.migrate);
            save(p, &first.notes).unwrap();
            assert_eq!(fs::read(old).unwrap(), OLD);
            assert_eq!(
                fs::read(p).unwrap(),
                fs::read(p.with_extension("bak")).unwrap()
            );
            let second = load(p, old, unexpected).unwrap().unwrap();
            assert!(!second.migrate);
            assert_eq!(second.notes[0].text, "legacy");
        })
    }

    #[test]
    fn unchanged_exit_preserves_previous_snapshot() {
        sandbox(|p, _| {
            fs::write(p, OLD).unwrap();
            let mut n = decode(OLD).unwrap();
            n[0].text = "修改".into();
            save(p, &n).unwrap();
            save(p, &n).unwrap();
            assert_eq!(fs::read(p.with_extension("bak")).unwrap(), OLD);
        })
    }

    #[test]
    fn invalid_data_cannot_fall_back_to_legacy() {
        sandbox(|p, old| {
            fs::write(old, OLD).unwrap();
            fs::write(p, b"[").unwrap();
            fs::write(p.with_extension("bak"), b"{}").unwrap();
            assert!(load(p, old, unexpected).is_err());
            assert_eq!(fs::read(p).unwrap(), b"[");
            assert_eq!(fs::read(p.with_extension("bak")).unwrap(), b"{}");
        })
    }

    #[test]
    fn missing_primary_prefers_backup() {
        sandbox(|p, old| {
            fs::write(old, b"[]").unwrap();
            fs::write(p.with_extension("bak"), OLD).unwrap();
            assert!(load(p, old, |_, _| Choice::Cancel).unwrap().is_none());
            assert!(!p.exists());
            let result = load(p, old, |_, _| Choice::Restore).unwrap().unwrap();
            assert_eq!(result.notes[0].text, "legacy");
            assert_eq!(fs::read(p).unwrap(), OLD);
        })
    }

    #[test]
    fn incomplete_save_keeps_both_versions() {
        sandbox(|p, old| {
            let pending = p.with_extension("pending");
            fs::write(p, OLD).unwrap();
            fs::write(&pending, b"[]").unwrap();
            assert!(load(p, old, |_, _| Choice::Cancel).unwrap().is_none());
            load(p, old, |_, keep| {
                assert!(keep);
                Choice::Keep
            })
            .unwrap();
            assert_eq!(fs::read(p).unwrap(), OLD);
            assert_eq!(fs::read(p.with_extension("saved-1")).unwrap(), b"[]");
            fs::write(&pending, b"[]").unwrap();
            load(p, old, |_, _| Choice::Restore).unwrap();
            assert_eq!(fs::read(p).unwrap(), b"[]");
            assert_eq!(fs::read(p.with_extension("saved-2")).unwrap(), OLD);
        })
    }

    #[test]
    fn invalid_section_index_never_replaces_backup() {
        sandbox(|p, old| {
            let mut n = decode(OLD).unwrap();
            n[0].active = 1;
            fs::write(p, serde_json::to_vec(&n).unwrap()).unwrap();
            fs::write(p.with_extension("bak"), OLD).unwrap();
            assert!(save(p, &[]).is_err());
            assert_eq!(fs::read(p.with_extension("bak")).unwrap(), OLD);
            load(p, old, |_, has_alternative| {
                if has_alternative {
                    Choice::Keep
                } else {
                    Choice::Restore
                }
            })
            .unwrap();
            assert_eq!(fs::read(p).unwrap(), OLD);
            assert_eq!(fs::read(p.with_extension("saved-2")).unwrap(), b"[]");
        })
    }

    #[test]
    fn exclusive_lock_still_allows_pending_snapshot() {
        use std::os::windows::fs::OpenOptionsExt;
        sandbox(|p, old| {
            fs::write(p, OLD).unwrap();
            let locked = File::options().read(true).share_mode(0).open(p).unwrap();
            assert!(save(p, &[]).is_err());
            drop(locked);
            assert_eq!(fs::read(p).unwrap(), OLD);
            let result = load(p, old, |_, _| Choice::Restore).unwrap().unwrap();
            assert!(result.notes.is_empty());
        })
    }

    #[test]
    fn failed_backup_write_leaves_latest_edit_recoverable() {
        sandbox(|p, old| {
            fs::write(p, OLD).unwrap();
            let block = p.with_extension("bak.writing");
            fs::create_dir(&block).unwrap();
            assert!(save(p, &[]).is_err());
            assert_eq!(fs::read(p).unwrap(), OLD);
            fs::remove_dir(block).unwrap();
            let recovered = load(p, old, |_, _| Choice::Restore).unwrap().unwrap();
            assert!(recovered.notes.is_empty());
            assert_eq!(fs::read(p.with_extension("saved-1")).unwrap(), OLD);
        })
    }
}
