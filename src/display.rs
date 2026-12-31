//! Keep logical dimensions local to the window being dispatched, including nested messages.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};

pub struct Scale(i32);
impl Drop for Scale {
    fn drop(&mut self) {
        DPI.set(self.0);
    }
}

pub fn enter(dpi: i32) -> Scale {
    let old = DPI.get();
    // Creator uses a fixed system-aware surface at runtime, while its unit
    // tests still exercise the shared scaling math at several explicit DPIs.
    if (cfg!(test) || !cfg!(feature = "creator")) && (48..=960).contains(&dpi) {
        DPI.set(dpi);
    }
    Scale(old)
}

pub unsafe fn window(h: HWND) -> Scale {
    enter(GetDpiForWindow(h) as i32)
}
pub unsafe fn at(point: POINT) -> Scale {
    on_monitor(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST))
}

pub unsafe fn on_monitor(monitor: HMONITOR) -> Scale {
    let mut x = 0;
    let mut y = 0;
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    enter(x as i32)
}

// Work in signed physical coordinates. Never snap the window mid-drag.
pub unsafe fn work_area(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO::default();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor, &mut info) == 0 {
        return None;
    }
    let a = info.rcWork;
    (a.left < a.right && a.top < a.bottom).then_some(a)
}

fn inside(a: RECT, r: RECT) -> bool {
    r.left >= a.left && r.top >= a.top && r.right <= a.right && r.bottom <= a.bottom
}

// A note straddling a shared edge can be fully usable. Reject gaps and taskbars.
fn spans(a: RECT, b: RECT, r: RECT) -> bool {
    let horizontal = (a.right == b.left || b.right == a.left)
        && r.top >= a.top.max(b.top)
        && r.bottom <= a.bottom.min(b.bottom);
    let vertical = (a.bottom == b.top || b.bottom == a.top)
        && r.left >= a.left.max(b.left)
        && r.right <= a.right.min(b.right);
    (horizontal || vertical)
        && inside(
            RECT {
                left: a.left.min(b.left),
                top: a.top.min(b.top),
                right: a.right.max(b.right),
                bottom: a.bottom.max(b.bottom),
            },
            r,
        )
}

pub(super) fn fit(a: RECT, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    let w = w.clamp(1, a.right - a.left);
    let h = h.clamp(1, a.bottom - a.top);
    (
        x.clamp(a.left, a.right - w),
        y.clamp(a.top, a.bottom - h),
        w,
        h,
    )
}
pub unsafe fn placement(a: RECT, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    if a.right <= a.left || a.bottom <= a.top {
        return (x, y, w, h);
    }
    let r = RECT {
        left: x,
        top: y,
        right: x.saturating_add(w),
        bottom: y.saturating_add(h),
    };
    if inside(a, r) {
        return (x, y, w, h);
    }
    let other = POINT {
        x: if x < a.left {
            x
        } else {
            r.right.saturating_sub(1)
        },
        y: if y < a.top {
            y
        } else {
            r.bottom.saturating_sub(1)
        },
    };
    if work_area(MonitorFromPoint(other, MONITOR_DEFAULTTONULL)).is_some_and(|b| spans(a, b, r)) {
        return (x, y, w, h);
    }
    fit(a, x, y, w, h)
}

pub unsafe fn position(h: HWND, size: Option<(i32, i32)>) {
    if IsIconic(h) != 0 {
        return;
    }
    let Some(r) = bounds(h) else { return };
    let old = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let (width, height) = size.unwrap_or((old.2, old.3));
    let area = work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST));
    let next = area.map_or((old.0, old.1, width, height), |a| {
        placement(a, old.0, old.1, width, height)
    });
    if old != next {
        SetWindowPos(
            h,
            nil(),
            next.0,
            next.1,
            next.2,
            next.3,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[derive(Default)]
pub struct Drag {
    origin: Option<(i32, i32)>,
    moving: bool,
}

impl Drag {
    pub unsafe fn begin(h: HWND) -> Self {
        Self {
            origin: bounds(h).map(|r| (r.left, r.top)),
            moving: false,
        }
    }

    pub fn mark_move(&mut self) {
        self.moving = true;
    }

    fn should_snap(self, r: RECT, shift: bool) -> bool {
        self.moving && !shift && self.origin.is_some_and(|start| start != (r.left, r.top))
    }

    pub unsafe fn finish(self, h: HWND) {
        let Some(r) = bounds(h) else { return };
        if !self.should_snap(r, GetAsyncKeyState(VK_SHIFT as i32) < 0) || !preferences::read().snap
        {
            return;
        }
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let Some(area) = work_area(monitor) else {
            return;
        };
        let _scale = window(h);
        let peers = handles().into_iter().filter_map(|peer| {
            (peer != h && IsWindowVisible(peer) != 0 && IsIconic(peer) == 0)
                .then(|| bounds(peer))
                .flatten()
        });
        let (dx, dy) = snap_offsets(r, area, px(12), px(32), peers);
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        for (dx, dy) in [(dx, dy), (dx, 0), (0, dy)] {
            if dx == 0 && dy == 0 {
                continue;
            }
            let x = r.left + dx;
            let y = r.top + dy;
            if placement(area, x, y, width, height) == (x, y, width, height) {
                SetWindowPos(
                    h,
                    nil(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }
        }
    }
}

unsafe fn bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    (GetWindowRect(h, &mut r) != 0).then_some(r)
}

fn snap_offsets(
    r: RECT,
    area: RECT,
    threshold: i32,
    nearby: i32,
    peers: impl IntoIterator<Item = RECT>,
) -> (i32, i32) {
    let mut x = None;
    let mut y = None;
    let offer = |best: &mut Option<i32>, offset: i32| {
        if offset.abs() <= threshold && best.is_none_or(|old| offset.abs() < old.abs()) {
            *best = Some(offset);
        }
    };
    for delta in [area.left - r.left, area.right - r.right] {
        offer(&mut x, delta);
    }
    for delta in [area.top - r.top, area.bottom - r.bottom] {
        offer(&mut y, delta);
    }
    for p in peers {
        if p.top - r.bottom <= nearby && r.top - p.bottom <= nearby {
            for delta in [
                p.left - r.left,
                p.right - r.right,
                p.left - r.right,
                p.right - r.left,
            ] {
                offer(&mut x, delta);
            }
        }
        if p.left - r.right <= nearby && r.left - p.right <= nearby {
            for delta in [
                p.top - r.top,
                p.bottom - r.bottom,
                p.top - r.bottom,
                p.bottom - r.top,
            ] {
                offer(&mut y, delta);
            }
        }
    }
    (x.unwrap_or(0), y.unwrap_or(0))
}

pub fn grip(p: POINT, width: i32, height: i32, fold: bool, depth: u8) -> Option<u32> {
    let band = px((depth as i32 * 3 + 3).max(6));
    let corner = px(14);
    let x = p.x.min(width - 1 - p.x);
    let y = p.y.min(height - 1 - p.y);
    let left = p.x < width / 2;
    let top = p.y < height / 2;
    if !fold && x < corner && y < corner {
        return Some(match (left, top) {
            (true, true) => HTTOPLEFT,
            (true, false) => HTBOTTOMLEFT,
            (false, true) => HTTOPRIGHT,
            (false, false) => HTBOTTOMRIGHT,
        });
    }
    if x < band {
        return Some(if left { HTLEFT } else { HTRIGHT });
    }
    if !fold && y < band {
        return Some(if top { HTTOP } else { HTBOTTOM });
    }
    None
}

fn scaled(value: i32, from: i32, to: i32) -> i32 {
    ((value as i64 * to as i64 + from as i64 / 2) / from as i64).clamp(1, i32::MAX as i64) as i32
}

pub unsafe fn resize(h: HWND, dpi: i32, r: RECT) {
    if !(48..=960).contains(&dpi) {
        return;
    }
    let _scale = enter(dpi);
    let (fold, e, t, style, smooth) = with(h, |v| {
        if v.n.fold {
            // Always scale from the original expanded height, not a rounded intermediate.
            let (height, base) = *v.folded_size.get_or_insert((v.n.height, v.dpi));
            v.n.height = scaled(height, base, dpi);
        }
        v.dpi = dpi;
        if !v.editing {
            v.cache = None;
        }
        (
            v.n.fold,
            v.edit,
            v.title_edit,
            v.n.style.clone().unwrap(),
            v.n.smooth_edit,
        )
    });
    let mut start = 0u32;
    let mut end = 0u32;
    SendMessageW(
        e,
        0xb0,
        (&mut start as *mut u32) as usize,
        (&mut end as *mut u32) as isize,
    );
    let f = editor_font(&style, smooth);
    if !f.is_null() {
        let old = with(h, |v| std::mem::replace(&mut v.font, f));
        // Font, ink and paragraph changes are display updates, not user edits.
        let pause = input::PauseUndo::begin(e);
        SendMessageW(e, WM_SETFONT, f as usize, 0);
        if pause.is_some() && !input::composing(e) {
            editor::sync_editor(h);
        } else {
            editor::sync_colors(h, e);
        }
        DeleteObject(old);
    }
    if !t.is_null() {
        let title = typeface(&style, style.title_size, true, false);
        if !title.is_null() {
            let old = with(h, |v| std::mem::replace(&mut v.title_font, title));
            SendMessageW(t, WM_SETFONT, title as usize, 0);
            DeleteObject(old);
        }
    }
    let height = if fold {
        px(style.bar)
    } else {
        (r.bottom - r.top).max(px(120))
    };
    SetWindowPos(
        h,
        nil(),
        r.left,
        r.top,
        (r.right - r.left).max(px(220)),
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
    layout(h);
    SendMessageW(e, 0xb1, start as usize, end as isize);
    if with(h, |v| v.editing) {
        if t.is_null() {
            SendMessageW(e, 0xb7, 0, 0);
        }
        InvalidateRect(h, null(), 1);
    } else {
        render(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_windows_restore_scale() {
        let _initial = enter(96);
        {
            let _a = enter(120);
            assert_eq!(px(16), 20);
            {
                let _b = enter(192);
                assert_eq!(px(16), 32);
            }
            assert_eq!(px(16), 20);
        }
        assert_eq!(px(16), 16);
    }
    #[test]
    fn grip_is_symmetric_at_all_scales() {
        for dpi in [96, 120, 144, 168, 192] {
            let _scale = enter(dpi);
            let (w, h) = (px(310), px(220));
            for depth in 0..=2 {
                let edge = px(3 * depth as i32 + 2);
                let corner = px(11);
                for (x, y, result) in [
                    (corner, corner, HTTOPLEFT),
                    (w - 1 - corner, corner, HTTOPRIGHT),
                    (corner, h - 1 - corner, HTBOTTOMLEFT),
                    (w - 1 - corner, h - 1 - corner, HTBOTTOMRIGHT),
                    (edge, h / 2, HTLEFT),
                    (w - 1 - edge, h / 2, HTRIGHT),
                    (w / 2, edge, HTTOP),
                    (w / 2, h - 1 - edge, HTBOTTOM),
                ] {
                    assert_eq!(grip(POINT { x, y }, w, h, false, depth), Some(result));
                }
                for x in [px(20), px(86), w - px(22)] {
                    assert_eq!(grip(POINT { x, y: px(18) }, w, h, false, depth), None);
                }
                assert_eq!(grip(POINT { x: w / 2, y: 0 }, w, px(36), true, depth), None);
                assert_eq!(
                    grip(POINT { x: edge, y: px(18) }, w, px(36), true, depth),
                    Some(HTLEFT)
                );
            }
        }
    }

    #[test]
    fn safe_bounds_include_negative_desktops_and_taskbar_offsets() {
        let a = RECT {
            left: -2240,
            top: 50,
            right: 0,
            bottom: 1340,
        };
        assert_eq!(fit(a, -470, 140, 380, 232), (-470, 140, 380, 232));
        assert_eq!(fit(a, -220, 1288, 380, 232), (-380, 1108, 380, 232));
        assert_eq!(
            fit(a, i32::MIN, i32::MAX, 5000, 4000),
            (-2240, 50, 2240, 1290)
        );
        assert_eq!(fit(a, -380, 1288, 380, 52), (-380, 1288, 380, 52));
    }

    #[test]
    fn group_prompt_fits_beside_a_folded_note_at_both_screen_edges() {
        for dpi in [96, 120, 144, 168, 192] {
            let _scale = enter(dpi);
            for left in [-2240, 0] {
                let area = RECT {
                    left,
                    top: 48,
                    right: left + 2240,
                    bottom: 1380,
                };
                let (w, h) = (px(318), px(131));
                let (x, y) = (area.right - px(220), area.bottom - px(36));
                assert_eq!(
                    fit(area, x, y, w, h),
                    (area.right - w, area.bottom - h, w, h)
                );
                assert_eq!(fit(area, left - 20, 0, w, h), (left, area.top, w, h));
            }
        }
    }

    #[test]
    fn shared_edges_allow_straddling_but_not_gaps_or_taskbars() {
        let a = RECT {
            left: -2240,
            top: 0,
            right: 0,
            bottom: 1340,
        };
        let b = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1380,
        };
        let r = RECT {
            left: -190,
            top: 100,
            right: 190,
            bottom: 332,
        };
        assert!(spans(a, b, r) && spans(b, a, r));
        assert!(!spans(a, RECT { left: 10, ..b }, r));
        assert!(!spans(a, b, RECT { bottom: 1350, ..r }));
        let top = RECT {
            left: 100,
            top: -900,
            right: 1500,
            bottom: 0,
        };
        assert!(spans(
            top,
            b,
            RECT {
                left: 200,
                right: 580,
                top: -120,
                bottom: 120
            }
        ));
    }

    #[test]
    fn snap_edges_use_the_current_dpi_and_signed_work_area() {
        let area = RECT {
            left: -1920,
            top: 48,
            right: 0,
            bottom: 1080,
        };
        let note = RECT {
            left: -1903,
            top: 58,
            right: -1453,
            bottom: 358,
        };
        let _base = enter(96);
        assert_eq!(snap_offsets(note, area, px(12), px(32), []), (0, -10));
        let _mixed = enter(144);
        assert_eq!(snap_offsets(note, area, px(12), px(32), []), (-17, -10));
    }

    #[test]
    fn nearby_notes_dock_and_align_without_pulling_toward_distant_notes() {
        let area = RECT {
            left: -1920,
            top: 40,
            right: 0,
            bottom: 1000,
        };
        let note = RECT {
            left: -1200,
            top: 200,
            right: -900,
            bottom: 400,
        };
        let near = RECT {
            left: -893,
            top: 205,
            right: -693,
            bottom: 405,
        };
        let distant = RECT {
            left: -899,
            top: 700,
            right: -699,
            bottom: 900,
        };
        assert_eq!(snap_offsets(note, area, 12, 32, [distant, near]), (7, 5));
        assert_eq!(snap_offsets(note, area, 12, 32, [distant]), (0, 0));
        let closer = RECT {
            left: -898,
            top: 195,
            right: -690,
            bottom: 395,
        };
        assert_eq!(snap_offsets(note, area, 12, 32, [near, closer]), (2, 5));
    }

    #[test]
    fn shift_resize_and_cancel_bypass_magnetic_positioning() {
        let moved = RECT {
            left: -120,
            top: 100,
            right: 180,
            bottom: 300,
        };
        let mark = |origin, moving| Drag {
            origin: Some(origin),
            moving,
        };
        assert!(mark((-125, 90), true).should_snap(moved, false));
        assert!(!mark((-125, 90), true).should_snap(moved, true));
        assert!(!mark((-125, 90), false).should_snap(moved, false));
        assert!(!mark((-120, 100), true).should_snap(moved, false));
    }

    #[test]
    fn folded_height_round_trip() {
        assert_eq!(scaled(scaled(315, 120, 192), 192, 120), 315);
    }
}
