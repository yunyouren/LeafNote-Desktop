//! Opt-in system shortcuts. Reserve the replacement before dropping a working key.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};

#[derive(Clone, Copy, PartialEq, Debug)]
struct Key(u32, u32);
impl Key {
    fn parse(text: &str) -> Result<Option<Self>, ()> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let mut parts = text.split('+').map(|part| part.trim().to_ascii_uppercase());
        let key = parts.next_back().ok_or(())?;
        let mut mods = 0;
        for part in parts {
            let flag = match part.as_str() {
                "CTRL" => MOD_CONTROL,
                "ALT" => MOD_ALT,
                "SHIFT" => MOD_SHIFT,
                _ => return Err(()),
            };
            if mods & flag != 0 {
                return Err(());
            }
            mods |= flag;
        }
        if mods.count_ones() < 2 || key.len() != 1 || !key.as_bytes()[0].is_ascii_alphanumeric() {
            return Err(());
        }
        Ok(Some(Self(mods, key.as_bytes()[0] as u32)))
    }
    fn name(self) -> String {
        let mut name = String::new();
        for (flag, text) in [
            (MOD_CONTROL, "Ctrl+"),
            (MOD_ALT, "Alt+"),
            (MOD_SHIFT, "Shift+"),
        ] {
            if self.0 & flag != 0 {
                name.push_str(text)
            }
        }
        name.push(self.1 as u8 as char);
        name
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    key: Option<Key>,
    active: Option<i32>,
}
thread_local! { static SLOTS:Cell<[Slot;4]>=const{Cell::new([Slot{key:None,active:None};4])}; }
const SUGGEST: [&str; 4] = ["Ctrl+Alt+N", "Ctrl+Alt+H", "Ctrl+Alt+F", "Ctrl+Alt+G"];

pub fn hint(i: usize) -> String {
    match SLOTS.get()[i] {
        Slot { key: None, .. } => "未设置".into(),
        Slot {
            key: Some(k),
            active: None,
        } => format!("{} · 冲突", k.name()),
        Slot { key: Some(k), .. } => k.name(),
    }
}
fn file() -> PathBuf {
    path().with_file_name("hotkeys.json")
}
fn parse_names(bytes: &[u8]) -> Option<Vec<String>> {
    let names: Vec<String> = serde_json::from_slice(bytes).ok()?;
    matches!(names.len(), 3 | 4).then_some(names)
}
#[test]
fn shortcut_file_versions() {
    for n in 0..=5 {
        let data = serde_json::to_vec(&vec!["Ctrl+Alt+N"; n]).unwrap();
        assert_eq!(parse_names(&data).is_some(), n == 3 || n == 4);
    }
    assert!(parse_names(br#"["","","",null]"#).is_none());
}
pub unsafe fn load(h: HWND) {
    let Ok(bytes) = fs::read(file()) else { return };
    let Some(names) = parse_names(&bytes) else {
        return;
    };
    let mut slots = SLOTS.get();
    for (i, name) in names.iter().enumerate() {
        if let Ok(Some(key)) = Key::parse(name) {
            let id = 100 + i as i32;
            slots[i] = Slot {
                key: Some(key),
                active: (RegisterHotKey(h, id, key.0 | MOD_NOREPEAT, key.1) != 0).then_some(id),
            };
        }
    }
    SLOTS.set(slots);
}

unsafe fn change(h: HWND, i: usize, key: Option<Key>) -> Result<(), &'static str> {
    let mut slots = SLOTS.get();
    let old = slots[i];
    if old.key == key && old.active.is_some() {
        return Ok(());
    }
    if key.is_some()
        && slots
            .iter()
            .enumerate()
            .any(|(j, s)| i != j && s.key == key)
    {
        return Err("这个组合已分配给另一项轻笺操作。");
    }
    let mut active = None;
    if let Some(k) = key {
        let base = 100 + i as i32;
        let id = if old.active == Some(base) {
            base + slots.len() as i32
        } else {
            base
        };
        if RegisterHotKey(h, id, k.0 | MOD_NOREPEAT, k.1) == 0 {
            return Err("系统无法注册该组合，可能已被占用。原设置未变。");
        }
        active = Some(id);
    }
    slots[i] = Slot { key, active };
    let names = slots.map(|s| s.key.map(Key::name).unwrap_or_default());
    let names = if names[3].is_empty() {
        &names[..3]
    } else {
        &names[..]
    };
    if storage::replace(&file(), &serde_json::to_vec(names).unwrap()).is_err() {
        if let Some(id) = active {
            UnregisterHotKey(h, id);
        }
        return Err("快捷键设置未能保存，已保留原设置。");
    }
    if let Some(id) = old.active {
        UnregisterHotKey(h, id);
    }
    SLOTS.set(slots);
    Ok(())
}
pub unsafe fn configure(h: HWND, i: usize) {
    let initial = SLOTS.get()[i]
        .key
        .map(Key::name)
        .unwrap_or_else(|| SUGGEST[i].into());
    if let Some(text) = theme::prompt(h, "输入组合键名称 · 清空可停用", &initial) {
        match Key::parse(&text) {
            Ok(key) => {
                if let Err(message) = change(h, i, key) {
                    warn(message)
                }
            }
            Err(()) => warn(
                "请输入两个或三个修饰键（Ctrl、Alt、Shift）加一个英文字母或数字，例如 Ctrl+Alt+N。",
            ),
        }
    }
}
pub unsafe fn dispatch(h: HWND, id: i32) {
    if windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) == 0 {
        return;
    }
    let Some(i) = SLOTS.get().iter().position(|s| s.active == Some(id)) else {
        return;
    };
    popup::close();
    match i {
        0 => action(h, 1),
        1 if workspace::current().is_some()
            && !handles().iter().any(|&a| IsWindowVisible(a) != 0) =>
        {
            workspace::reveal()
        }
        1 => action(
            h,
            if handles().iter().any(|&a| IsWindowVisible(a) != 0) {
                5
            } else {
                4
            },
        ),
        2 => popup::search(h),
        _ => popup::switcher(h),
    }
}

#[test]
fn shortcut_syntax() {
    for name in SUGGEST {
        assert_eq!(Key::parse(name).unwrap().unwrap().name(), name);
    }
    assert_eq!(
        Key::parse("alt + ctrl + 3"),
        Ok(Some(Key(MOD_ALT | MOD_CONTROL, 51)))
    );
    assert_eq!(Key::parse(" "), Ok(None));
    for bad in [
        "N",
        "Ctrl+V",
        "Alt+Alt+N",
        "Win+Alt+G",
        "Ctrl+Shift+",
        "Alt+Ctrl+中",
        "Ctrl+Alt+F1",
    ] {
        assert!(Key::parse(bad).is_err());
    }
}
