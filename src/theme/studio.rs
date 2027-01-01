use super::*;
use windows_sys::Win32::System::Memory::*;
pub const STUDIO: u32 = WM_APP + 91;
pub unsafe fn launch(h: HWND, resources: bool) {
    if active(h).is_some() {
        warn("这张便签的设置中心已打开。");
        return;
    }
    let exe = std::env::current_exe()
        .unwrap()
        .with_file_name("外观设置.exe");
    match std::process::Command::new(exe)
        .arg((h as usize).to_string())
        .args(resources.then_some("--resources"))
        .spawn()
    {
        Ok(c) => with(h, |v| v.studio = Some(c)),
        Err(_) => warn("请将外观设置.exe 放在轻笺主程序旁。"),
    }
}
fn active(h: HWND) -> Option<u32> {
    with(h, |v| {
        let c = v.studio.as_mut()?;
        if c.try_wait().ok()?.is_some() {
            v.studio = None;
            None
        } else {
            Some(c.id())
        }
    })
}
// Handle global commands separately so modal dialogs never hold the preview mapping.
unsafe fn studio_action(cmd: usize) -> isize {
    let host = HOST.get();
    match cmd {
        40..=42 => hotkeys::configure(host, cmd - 40),
        43..=46 => action(host, 910 + (cmd - 43) as i32),
        47 => action(host, 6),
        48 => preferences::open(),
        _ => return 0,
    }
    1
}
// The helper creates one volatile section. Only respond for the child of this note.
pub unsafe fn exchange(h: HWND, cmd: usize, pid: isize) -> isize {
    if active(h) != Some(pid as u32) {
        return 0;
    }
    if (40..=48).contains(&cmd) {
        return studio_action(cmd);
    }
    let map = OpenFileMappingW(
        FILE_MAP_ALL_ACCESS,
        0,
        wide(&format!("Local\\LeafStudio-{pid}")).as_ptr(),
    );
    if map.is_null() {
        return 0;
    }
    let len = 8 << 20;
    let view = MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, len);
    CloseHandle(map);
    if view.Value.is_null() {
        return 0;
    }
    let data = std::slice::from_raw_parts_mut(view.Value.cast::<u8>(), len);
    let result = process(h, cmd, data);
    UnmapViewOfFile(view);
    result.unwrap_or(0)
}
unsafe fn process(h: HWND, cmd: usize, data: &mut [u8]) -> Option<isize> {
    if cmd == 39 {
        let state = serde_json::json!({
            "startup": startup().exists(),
            "capture": hotkeys::hint(0),
            "show": hotkeys::hint(1),
            "search": hotkeys::hint(2),
        });
        let buf = serde_json::to_vec(&state).ok()?;
        data.get_mut(..buf.len())?.copy_from_slice(&buf);
        return Some(buf.len() as isize);
    }
    if cmd == 8 {
        return Some(with(h, |v| match v.n.page().map(|p| p.name()) {
            None => 1,
            Some("四方格") => 2,
            Some("康奈尔") => 3,
            Some("看板") => 4,
            Some("周计划") => 5,
            _ => 6,
        }));
    }
    if cmd == 9 {
        let mut layouts = serde_json::Map::new();
        layouts.insert("普通正文".into(), serde_json::Value::Null);
        for source in panels::BUILTINS {
            let template: serde_json::Value = serde_json::from_str(source).ok()?;
            layouts.insert(template.get("name")?.as_str()?.into(), template);
        }
        let buf = serde_json::to_vec(&layouts).ok()?;
        data.get_mut(..buf.len())?.copy_from_slice(&buf);
        return Some(buf.len() as isize);
    }
    if cmd == 7 {
        let (mut name, e, md) = with(h, |v| (v.n.title.clone(), v.edit, v.n.markdown));
        if let Some(c) = panels::caption(h) {
            name = c
        }
        if name.trim().is_empty() {
            let t = contents(e);
            name = t
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("未命名便签")
                .trim()
                .chars()
                .take(40)
                .collect();
        }
        if md {
            name = markdown::plain(name.trim_start_matches("# "));
        }
        let name: String = name.chars().take(40).collect();
        data[..name.len()].copy_from_slice(name.as_bytes());
        return Some(name.len() as isize);
    }
    if cmd == 0 || cmd == 1 {
        let s = if cmd == 0 { style(h) } else { Style::paper() };
        let buf = serde_json::to_vec(&s).ok()?;
        data.get_mut(..buf.len())?.copy_from_slice(&buf);
        return Some(buf.len() as isize);
    }
    let end = data.iter().take(65536).position(|x| *x == 0)?;
    let mut s: Style = serde_json::from_slice(&data[..end]).ok()?;
    s.sanitize();
    if cmd == 2 || (20..=24).contains(&cmd) {
        // Flush real edits independently. Apply to the live RichEdit only after
        // the candidate has reached disk, so failure preserves selection and undo.
        if files::editing(h) {
            edit(h, false);
            if files::editing(h) {
                return Some(-1);
            }
        }
        if !save() {
            return Some(-1);
        }
        let mut notes = snapshot();
        let index = handles().iter().position(|&a| a == h)?;
        let candidate = &mut notes[index];
        candidate.style = Some(s.clone());
        candidate.font = s.size;
        if cmd >= 20 {
            let plain = std::mem::take(&mut candidate.text);
            panels::select_builtin(candidate, 400 + (cmd - 20) as i32, &plain);
            candidate.text = plain;
        }
        if storage::commit_settings(&path(), &notes).is_err() {
            return Some(-1);
        }
        edit(h, false);
        install(h, s);
        if cmd >= 20 {
            panels::choose(h, 400 + (cmd - 20) as i32);
        }
        if with(h, |v| v.n.fold) {
            display::position(h, Some((rect(h).right, header(h))));
        }
        return Some(1);
    }
    if !(3..=6).contains(&cmd) {
        return None;
    }
    let state = with(h, |v| {
        (
            v.preview.replace(s),
            v.scroll,
            std::mem::take(&mut v.hits),
            v.cache.clone(),
        )
    });
    draw_note(h, Some((cmd, data)));
    with(h, |v| {
        v.preview = state.0;
        v.scroll = state.1;
        v.hits = state.2;
        v.cache = state.3;
    });
    Some(1)
}
