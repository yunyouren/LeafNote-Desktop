#![windows_subsystem = "windows"]
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    fs,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut as nil},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::SetFocus, Shell::*, WindowsAndMessaging::*},
    },
};
mod app;
mod archive_ui;
mod autosave;
#[cfg(feature = "creator")]
mod creator;
mod display;
mod history;
mod hotkeys;
mod input;
mod model;
mod platform;
mod popup;
mod preferences;
mod runtime;
mod storage;
mod theme;
mod workspace;
pub(crate) use app::{
    contents, dirty, path, save, save_before_exit, saved, snapshot, startup, warn,
};
use model::{Note, View};
pub(crate) use platform::windows::{
    action, add, add_inner, advanced, font, mode, procwin, rect, tray, ui_font, ui_weight, CLASS,
    COLORS,
};
use popup::menu;
pub(crate) use runtime::{handles, px, with, DPI, FAILED, HOST, PENDING, TASK, V};
use theme::editor::*;
use theme::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn recovery_choice(question: &str, has_alternative: bool) -> storage::Choice {
    let (hint, buttons) = if has_alternative {
        (
            "选择“取消”退出，不修改文件。",
            MB_YESNOCANCEL | MB_DEFBUTTON3,
        )
    } else {
        ("选择“否”退出，不修改文件。", MB_YESNO | MB_DEFBUTTON2)
    };
    let message = format!("{question}\n\n恢复前会将现有主文件另存为 notes.saved-序号。{hint}");
    match unsafe {
        MessageBoxW(
            nil(),
            wide(&message).as_ptr(),
            w!("轻笺 · 恢复便签"),
            buttons | MB_ICONWARNING,
        )
    } {
        IDYES => storage::Choice::Restore,
        IDNO if has_alternative => storage::Choice::Keep,
        _ => storage::Choice::Cancel,
    }
}
fn main() {
    app::run();
}
