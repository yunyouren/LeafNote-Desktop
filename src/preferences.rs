//! Read on new-note creation and drag completion. No poller or resident settings window.
use super::*;
#[derive(Deserialize)]
#[serde(default)]
pub struct Defaults {
    pub width: i32,
    pub height: i32,
    pub top: bool,
    pub markdown: bool,
    pub snap: bool,
}
impl Default for Defaults {
    fn default() -> Self {
        Self {
            width: 310,
            height: 252,
            top: false,
            markdown: false,
            snap: true,
        }
    }
}
fn parse(data: &[u8]) -> Defaults {
    let mut d: Defaults =
        serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))
            .unwrap_or_default();
    d.width = d.width.clamp(220, 1600);
    d.height = d.height.clamp(120, 1200);
    d
}
pub fn read() -> Defaults {
    fs::read(path().with_file_name("preferences.json"))
        .map_or_else(|_| Defaults::default(), |data| parse(&data))
}
pub unsafe fn open() {
    thread_local! {static CHILD:RefCell<Option<std::process::Child>>=const{RefCell::new(None)};}
    let opened = CHILD.with_borrow_mut(|child| {
        if child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
        {
            return Err("全局设置已打开。");
        }
        *child = std::env::current_exe().ok().and_then(|exe| {
            std::process::Command::new(exe.with_file_name("外观设置.exe"))
                .arg("--settings")
                .spawn()
                .ok()
        });
        child
            .as_ref()
            .map(|_| ())
            .ok_or("无法打开全局设置，请确认外观设置.exe 与主程序在同一目录。")
    });
    if let Err(message) = opened {
        warn(message)
    }
}
#[test]
fn compatibility_and_bounds() {
    let d = parse(b"bad");
    assert_eq!(
        (d.width, d.height, d.top, d.markdown, d.snap),
        (310, 252, false, false, true)
    );
    let d = parse(br#"{"width":2048,"height":0,"top":true,"snap":false}"#);
    assert_eq!(
        (d.width, d.height, d.top, d.markdown, d.snap),
        (1600, 120, true, false, false)
    );
}
