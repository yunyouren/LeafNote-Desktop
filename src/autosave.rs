//! Only the window thread schedules writes. Never queue copies of every edit.
use super::*;
use std::thread::{Builder, JoinHandle};

pub const DUE: usize = 1;
pub const POLL: usize = 2;
pub const COMPLETE: u32 = WM_APP + 92;

#[derive(Default)]
struct Flight {
    worker: Option<JoinHandle<bool>>,
    changed: bool,
    due: bool,
}

thread_local! {
    static FLIGHT: RefCell<Flight> = RefCell::new(Flight::default());
    static SERIAL: Cell<usize> = const { Cell::new(0) };
}

pub fn changed() {
    FLIGHT.with_borrow_mut(|f| f.changed = true);
}

pub unsafe fn request() {
    let host = HOST.get();
    KillTimer(host, DUE);
    if FLIGHT.with_borrow_mut(|f| {
        f.due = f.worker.is_some();
        f.due
    }) {
        return;
    }
    PENDING.set(true);
    let notes = snapshot();
    let file = path();
    let hwnd = host as usize;
    let tag = SERIAL.get().wrapping_add(1);
    SERIAL.set(tag);
    // A short-lived worker avoids a permanent idle thread.
    let result = Builder::new().spawn(move || {
        let ok = storage::save(&file, &notes).is_ok();
        drop(notes);
        PostMessageW(hwnd as HWND, COMPLETE, tag, 0);
        ok
    });
    match result {
        Ok(worker) => {
            FLIGHT.with_borrow_mut(|f| {
                f.worker = Some(worker);
                f.changed = false;
            });
            // Watchdog in case the message queue was full.
            if SetTimer(host, POLL, 250, None) == 0 {
                finish(tag);
            }
        }
        Err(_) => {
            save();
        }
    }
}

pub unsafe fn poll() {
    if FLIGHT.with_borrow(|f| f.worker.as_ref().is_some_and(JoinHandle::is_finished)) {
        finish(SERIAL.get());
    }
}

pub unsafe fn finish(tag: usize) {
    if tag != SERIAL.get() {
        return;
    }
    let flight = FLIGHT.take();
    let Some(worker) = flight.worker else { return };
    KillTimer(HOST.get(), POLL);
    let ok = worker.join().unwrap_or(false);
    if flight.due {
        request();
    } else if !flight.changed {
        saved(ok);
    }
    // A newer edit with its own debounce timer must remain pending.
}

pub unsafe fn drain() {
    KillTimer(HOST.get(), POLL);
    if let Some(worker) = FLIGHT.take().worker {
        let _ = worker.join();
    }
}
