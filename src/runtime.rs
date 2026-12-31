//! Process-local runtime state shared by the native window modules.
//!
//! These values are intentionally thread-local because Win32 dispatch and
//! RichEdit interaction stay on the UI thread. Keeping them in one module
//! makes the ownership rule visible without changing the existing message
//! protocol.

use super::*;
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;

thread_local! {
    pub(crate) static V: RefCell<Vec<View>> = const { RefCell::new(Vec::new()) };
    pub(crate) static HOST: Cell<HWND> = const { Cell::new(null_mut()) };
    pub(crate) static TASK: Cell<u32> = const { Cell::new(0) };
    pub(crate) static DPI: Cell<i32> = const { Cell::new(96) };
    pub(crate) static PENDING: Cell<bool> = const { Cell::new(false) };
    pub(crate) static FAILED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn px(x: i32) -> i32 {
    x * DPI.get() / 96
}

pub(crate) fn with<T>(h: HWND, f: impl FnOnce(&mut View) -> T) -> T {
    V.with_borrow_mut(|views| f(views.iter_mut().find(|view| view.hw == h).unwrap()))
}

pub(crate) fn handles() -> Vec<HWND> {
    V.with_borrow(|views| views.iter().map(|view| view.hw).collect())
}
