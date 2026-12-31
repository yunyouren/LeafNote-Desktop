//! Build recovery menus only on demand. Restoring never replaces a live window.
use super::*;
use history::{Entry, Kind};
use std::{
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn label(n: &Note) -> String {
    let source = if !n.title.trim().is_empty() {
        n.title.trim()
    } else {
        n.text.trim()
    };
    let name = source.lines().next().unwrap_or("未命名便签");
    let title: String = name.chars().filter(|c| !c.is_control()).take(36).collect();
    title.replace('&', "&&")
}
fn age(seconds: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let minutes = now.saturating_sub(seconds) / 60;
    match minutes {
        0 => "刚刚".into(),
        1..=59 => format!("{minutes} 分钟前"),
        60..=1439 => format!("{} 小时 {} 分钟前", minutes / 60, minutes % 60),
        _ => format!("{} 天 {} 小时前", minutes / 1440, minutes / 60 % 24),
    }
}
pub(super) unsafe fn choose(
    h: HWND,
    heading: &str,
    count: usize,
    mut name: impl FnMut(usize) -> String,
) -> Option<usize> {
    let mut start = 0;
    const PAGE: usize = 12;
    loop {
        let m = CreatePopupMenu();
        if m.is_null() {
            return None;
        }
        let end = (start + PAGE).min(count);
        let title = if count == 0 {
            "暂无可恢复的便签".into()
        } else {
            format!("{heading}  ·  {}–{end} / {count}", start + 1)
        };
        AppendMenuW(m, MF_GRAYED, 0, wide(&title).as_ptr());
        for i in start..end {
            AppendMenuW(m, 0, i - start + 1, wide(&name(i)).as_ptr());
        }
        if start > 0 {
            AppendMenuW(m, 0, 101, w!("上一页"));
        }
        if end < count {
            AppendMenuW(m, 0, 102, w!("下一页"));
        }
        let mut pt = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(h);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
        DestroyMenu(m);
        PostMessageW(h, WM_NULL, 0, 0);
        match id {
            101 => start -= PAGE,
            102 => start = end,
            1..=12 => return Some(start + id as usize - 1),
            _ => return None,
        }
    }
}

pub(super) fn export(file: &Path, notes: &[Note]) -> io::Result<()> {
    // Shared JSON must not expose absolute local paths or open files on another machine.
    let mut clean = notes.to_vec();
    for note in &mut clean {
        note.files = Default::default();
    }
    let bytes = serde_json::to_vec(&clean)?;
    if bytes.len() as u64 > history::MAX_IMPORT_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut out = fs::File::create_new(file)?;
    out.write_all(&bytes)?;
    out.sync_all()
}

unsafe fn restore(note: Note, trash: Option<&Entry>) {
    add(Some(note));
    if save() {
        if let Some(entry) = trash {
            if history::remove_trash(&path(), entry).is_err() {
                warn("已恢复便签，但回收站副本仍在。");
            }
        }
    }
}
unsafe fn select_note(h: HWND, mut notes: Vec<Note>) {
    if let Some(index) = choose(h, "选择一张恢复为新便签", notes.len(), |i| {
        label(&notes[i])
    }) {
        restore(notes.swap_remove(index), None);
    }
}
unsafe fn browse(h: HWND, kind: Kind) -> io::Result<()> {
    let file = path();
    let entries = history::list(&file, kind)?;
    let trash = kind == Kind::Trash;
    let Some(i) = choose(
        h,
        if trash {
            "点击恢复便签"
        } else {
            "选择历史版本"
        },
        entries.len(),
        |i| {
            let e = &entries[i];
            if trash {
                let text = history::read(&file, e)
                    .ok()
                    .and_then(|v| v.first().map(label))
                    .unwrap_or_else(|| "无法读取".into());
                format!("{text}\t{}", age(e.seconds))
            } else {
                format!("版本 {}  ·  {}", entries.len() - i, age(e.seconds))
            }
        },
    ) else {
        return Ok(());
    };
    let entry = &entries[i];
    let mut notes = history::read(&file, entry)?;
    if trash {
        let note = notes.pop().ok_or(io::ErrorKind::InvalidData)?;
        restore(note, Some(entry));
    } else {
        select_note(h, notes);
    }
    Ok(())
}
pub unsafe fn command(h: HWND, id: i32) {
    if id == 910 || id == 911 {
        if browse(
            h,
            if id == 910 {
                Kind::Trash
            } else {
                Kind::Snapshot
            },
        )
        .is_err()
        {
            warn("无法读取恢复记录。请检查文件是否完整、目录是否可读。");
        }
        return;
    }
    let save_as = id == 912;
    let Some(file) = pick_file(
        h,
        save_as,
        w!("轻笺备份（明文）\0*.leafnotes\0"),
        false,
        w!("leafnotes"),
    ) else {
        return;
    };
    if save_as {
        for a in handles() {
            title_end(a, true);
        }
        match export(&file, &snapshot()) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                warn("不会覆盖已有备份，请选择新文件名。")
            }
            Err(_) => warn("导出失败，请检查磁盘空间、目录权限或备份是否超过 64 MiB。"),
        }
    } else {
        match history::read_export(&file) {
            Ok(mut notes) => {
                for n in &mut notes {
                    n.files = Default::default();
                }
                select_note(h, notes)
            }
            Err(_) => warn("无法读取备份。请确认文件完整且不超过 64 MiB。"),
        }
    }
}
