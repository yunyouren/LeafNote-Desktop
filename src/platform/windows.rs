//! Win32 window creation, interaction, and message dispatch.
//!
//! This module is the platform boundary for the native desktop surface. It
//! intentionally keeps the existing message protocol while exposing a small
//! set of crate-level functions used by persistence and feature modules.

use super::super::*;

/// Registered window class shared by the host and note windows.
pub(crate) const CLASS: *const u16 = w!("LeafNote.Desktop.2");
/// Tray callback message.
pub(crate) const TRAY: u32 = WM_APP + 3;
/// Legacy starter palette used when a note has no explicit style yet.
pub(crate) const COLORS: [u32; 6] = [0xc6efff, 0xd8f2dc, 0xffebda, 0xe5defe, 0xfce2ec, 0xf5f6f7];

pub(crate) unsafe fn owner() -> HWND {
    FindWindowW(w!("Progman"), null())
}
pub(crate) unsafe fn mode(h: HWND) {
    let top = with(h, |v| v.n.top);
    SetWindowLongPtrW(h, GWLP_HWNDPARENT, if top { 0 } else { owner() as isize });
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    SetWindowPos(
        h,
        if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
        0,
        0,
        0,
        0,
        flags,
    );
    if !top {
        SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, flags);
    }
    InvalidateRect(h, null(), 1);
}
pub(crate) unsafe fn rect(h: HWND) -> RECT {
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    r
}
pub(crate) unsafe fn font(sz: i32) -> HFONT {
    ui_font(sz, CLEARTYPE_QUALITY as u32)
}
pub(crate) unsafe fn ui_font(sz: i32, quality: u32) -> HFONT {
    ui_weight(sz, 400, quality)
}
pub(crate) unsafe fn ui_weight(sz: i32, weight: i32, quality: u32) -> HFONT {
    CreateFontW(
        -px(sz),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        quality,
        0,
        w!("Microsoft YaHei UI"),
    )
}
pub(crate) unsafe fn add(mut note: Option<Note>) {
    // Restored copies keep their group but cannot select another workspace.
    if let Some(n) = &mut note {
        n.in_workspace = workspace::current().as_ref() == Some(&n.group);
        workspace::inherit(n);
    }
    add_inner(note, false);
}
pub(crate) unsafe fn add_inner(note: Option<Note>, hidden: bool) {
    let _initial = display::enter(GetDpiForSystem() as i32);
    let i = handles().len() as i32 % 10;
    let mut a: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut a as *mut RECT).cast(), 0);
    let fresh = note.is_none();
    let mut n = note.unwrap_or_else(|| {
        let d = preferences::read();
        let active = workspace::current();
        let in_workspace = active.is_some();
        let group = active.unwrap_or_default();
        Note {
            files: Default::default(),
            in_workspace,
            group_meta: workspace::meta(&group).unwrap_or_default(),
            group,
            pages: vec![],
            active: 0,
            x: a.right - px(d.width + 30 + (i % 3) * (d.width + 14) + (i / 6) * 24),
            y: a.top + px(36 + ((i / 3) % 2) * (d.height + 16) + (i / 6) * 42),
            width: px(d.width),
            height: px(d.height),
            text: String::new(),
            top: d.top,
            fold: false,
            color: i as usize % 6,
            alpha: 255,
            font: 16,
            style: default_style(),
            todo: false,
            title: String::new(),
            markdown: d.markdown,
            smooth_edit: false,
        }
    });
    if n.pages.iter().any(|p| !p.valid()) || n.active > n.pages.len() {
        warn("便签分区数据异常，已保留原文件。");
        std::process::exit(1);
    }
    n.files.sanitize();
    n.color %= 6;
    if n.style.is_none() {
        let mut t = Style::paper();
        t.size = n.font.clamp(12, 28);
        t.bg = rgb(COLORS[n.color]);
        t.opacity = (n.alpha as u32 * 100 / 255) as u8;
        n.style = Some(t);
    }
    n.style.as_mut().unwrap().sanitize();

    n.alpha = n.alpha.max(140);
    n.font = n.font.clamp(12, 28);
    let saved_height = if n.fold {
        px(n.style.as_ref().unwrap().bar)
    } else {
        n.height
    };
    let saved = RECT {
        left: n.x,
        top: n.y,
        right: n.x.saturating_add(n.width.max(1)),
        bottom: n.y.saturating_add(saved_height.max(1)),
    };
    let mut monitor = MonitorFromRect(&saved, MONITOR_DEFAULTTONULL);
    if monitor.is_null() {
        n.x = a.left + px(24 + i * 18);
        n.y = a.top + px(24 + i * 18);
        monitor = MonitorFromPoint(POINT { x: n.x, y: n.y }, MONITOR_DEFAULTTONEAREST);
    }
    let _monitor = display::on_monitor(monitor);
    if let Some(work) = display::work_area(monitor) {
        a = work;
    }
    n.width = n.width.clamp(px(220), (a.right - a.left).max(px(220)));
    n.height = n.height.clamp(px(120), (a.bottom - a.top).max(px(120)));
    let height = if n.fold {
        px(n.style.as_ref().unwrap().bar)
    } else {
        n.height
    };
    let (x, y, width, height) = display::placement(a, n.x, n.y, n.width, height);
    n.x = x;
    n.y = y;
    n.width = width;
    if !n.fold {
        n.height = height;
    }
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        CLASS,
        w!("轻笺"),
        WS_POPUP | WS_CLIPCHILDREN,
        n.x,
        n.y,
        n.width,
        height,
        nil(),
        nil(),
        GetModuleHandleW(null()),
        null(),
    );
    let e = CreateWindowExW(
        0,
        w!("RICHEDIT50W"),
        null(),
        WS_CHILD | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32,
        0,
        0,
        0,
        0,
        h,
        nil(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() || e.is_null() {
        warn("窗口创建失败，原始数据已保留。");
        std::process::exit(1);
    }
    let _window = display::window(h);
    input::observe(e);
    SendMessageW(e, WM_USER + 89, 2, 0);
    SendMessageW(e, WM_USER + 53, 0, 0x7ffffffe);
    SendMessageW(e, 0xc2, 0, wide(&n.text).as_ptr() as isize);
    SendMessageW(e, WM_USER + 69, 0, 1);
    n.font = n.style.as_ref().unwrap().size;
    let f = editor_font(n.style.as_ref().unwrap(), n.smooth_edit);
    let brush = CreateSolidBrush(COLORS[n.color]);

    editor::reading_corners(h);
    V.with_borrow_mut(|v| {
        v.push(View {
            reader: Default::default(),
            dpi: DPI.get(),
            folded_size: None,
            panels: Default::default(),
            title_edit: nil(),
            title_font: nil(),
            title_auto: false,
            studio: None,
            targets: vec![],
            hits: vec![],
            editing: false,
            input_frame: nil(),
            hover: false,
            hot_tool: None,
            pressed_tool: None,
            preview: None,
            markdown_preview: None,
            scroll: 0,
            soft_start: 0,
            failed: false,
            cache: None,
            hidden: false,
            resizing: false,
            drag: Default::default(),
            source: None,
            hw: h,
            edit: e,
            brush,
            font: f,
            n,
        })
    });
    SendMessageW(e, 0xc5, 0x7ffffffe, 0);
    SendMessageW(e, WM_SETFONT, f as usize, 1);
    sync_editor(h);
    SendMessageW(e, 0xcd, 0, 0); // EM_EMPTYUNDOBUFFER after initial formatting
    if cfg!(feature = "creator") {
        return;
    }
    DragAcceptFiles(h, 1);
    mode(h);
    layout(h);
    files::restore_scroll(h);
    if hidden {
        with(h, |v| v.hidden = true);
        return;
    }
    if files::active(h) {
        files::start(h);
    }
    render(h);
    ShowWindow(h, SW_SHOWNOACTIVATE);
    if IsWindowVisible(h) == 0 {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    if fresh {
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        edit(h, true);
    }
}
pub(crate) unsafe fn tray() {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = HOST.get();
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = TRAY;
    let mut mask = [0xffu8; 128];
    let mut color = [0u8; 4096];
    for y in 2..30 {
        for x in 3..29 {
            if x + y > 50 {
                continue;
            }
            mask[y * 4 + x / 8] &= !(128 >> (x % 8));
            let k = (y * 32 + x) * 4;
            color[k..k + 4].copy_from_slice(
                if (y == 10 || y == 11 || y == 16 || y == 17) && x > 7 && x < 24 {
                    &[61, 76, 98, 255]
                } else {
                    &[105, 215, 255, 255]
                },
            );
        }
    }
    d.hIcon = CreateIcon(
        GetModuleHandleW(null()),
        32,
        32,
        1,
        32,
        mask.as_ptr(),
        color.as_ptr(),
    );
    let tip = wide(concat!(
        "轻笺 ",
        env!("CARGO_PKG_VERSION"),
        " · 单击显示，右键管理"
    ));
    d.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &d);
    DestroyIcon(d.hIcon);
}
pub(crate) unsafe fn advanced(h: HWND) {
    let m = CreatePopupMenu();
    options(h, m);
    let mut p = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
    preview(h, 0);
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    if id > 0 {
        action(h, id);
    }
}
pub(crate) unsafe fn action(h: HWND, id: i32) {
    let _scale = display::window(h);
    if h != HOST.get() && files::busy(h) {
        return;
    }
    if h != HOST.get() && files::editing(h) {
        if matches!(id,47|140|38|161..=163|400..=445) {
            return;
        }
        if !matches!(id, 1 | 2 | 4..=7) {
            edit(h, false);
            if files::editing(h) {
                return;
            }
        }
    }
    match id {
        1 => add(None),
        2 => {
            with(h, |v| v.n.top = !v.n.top);
            mode(h);
            render(h);
        }
        3 => {
            edit(h, false);
            let (w, y) = with(h, |v| {
                v.n.fold = !v.n.fold;
                v.folded_size = None;
                if v.n.fold {
                    v.source = None;
                    v.resizing = false;
                }
                (
                    v.n.width,
                    if v.n.fold {
                        px(v.n.style.as_ref().unwrap().bar)
                    } else {
                        v.n.height
                    },
                )
            });
            // WM_SIZE lays out and paints the new surface once.
            if files::active(h) {
                files::start(h);
            }
            display::position(h, Some((w, y)));
        }
        4 | 5 => {
            if id == 4 && workspace::current().is_some() {
                if let Err(error) = workspace::apply(workspace::Change::Switch(None)) {
                    warn(error);
                }
                return;
            }
            for a in handles() {
                ShowWindow(a, if id == 4 { SW_RESTORE } else { SW_HIDE });
                if id == 4 {
                    mode(a);
                }
            }
        }
        6 => {
            let l = startup();
            let ok = if l.exists() {
                fs::remove_file(l).is_ok()
            } else {
                use std::os::windows::process::CommandExt;
                std::process::Command::new("powershell.exe").creation_flags(0x08000000).env("LEAF_EXE",std::env::current_exe().unwrap()).env("LEAF_LINK",&l).args(["-NoProfile","-NonInteractive","-Command","$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:LEAF_LINK);$s.TargetPath=$env:LEAF_EXE;$s.Save()"]).status().is_ok_and(|x|x.success())&&l.exists()
            };
            if !ok {
                warn("无法修改启动快捷方式。");
            }
        }
        7 => {
            if save_before_exit() {
                let mut d: NOTIFYICONDATAW = zeroed();
                d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
                d.hWnd = HOST.get();
                d.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &d);
                PostQuitMessage(0);
            }
            return;
        }
        910..=913 if h == HOST.get() => {
            archive_ui::command(h, id);
            return;
        }
        38 | 47 | 140 | 161..=163 | 400..=445 if h != HOST.get() && files::active(h) => return,
        400..=445 => panels::choose(h, id),
        38 | 140 | 161..=163 if panels::active(h) => {
            if id >= 161 {
                panels::choose(h, 415 + id - 161);
            } else {
                panels::choose(h, if id == 140 { 416 } else { 417 });
            }
        }
        150 | 918 => launch(h, id == 918),
        919 if h == HOST.get() => {
            preferences::open();
            return;
        }
        47 => title_start(h),
        10..=24 | 26..=399 => {
            change(h, id);
            return;
        }
        25 => {
            title_end(h, true);
            let text = contents(with(h, |v| v.edit));
            let note = with(h, |v| panels::snapshot(v, text));
            if history::trash(&path(), &note).is_err() {
                warn("无法写入回收站，已保留原便签。请检查磁盘空间和目录权限。");
                return;
            }
            let was_member = with(h, |v| v.n.in_workspace);
            DestroyWindow(h);
            V.with_borrow_mut(|v| {
                v.retain(|r| {
                    if r.hw == h {
                        DeleteObject(r.brush);
                        DeleteObject(r.font);
                        false
                    } else {
                        true
                    }
                })
            });
            workspace::prune_previous();
            if was_member && workspace::current().is_none() {
                workspace::reveal();
            }
            save();
            return;
        }
        _ => return,
    }
    dirty();
}
pub(crate) unsafe extern "system" fn procwin(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    let _scale = display::window(h);
    if h == HOST.get() {
        if msg == TASK.get() && msg != 0 {
            tray();
            for a in handles() {
                mode(a);
            }
            return 0;
        }
        match msg {
            WM_HOTKEY => {
                hotkeys::dispatch(h, w as i32);
                return 0;
            }
            TRAY => {
                if l as u32 == WM_RBUTTONUP {
                    menu(h);
                } else if l as u32 == WM_LBUTTONUP {
                    if workspace::current().is_some() {
                        workspace::reveal();
                    } else {
                        action(h, if handles().is_empty() { 1 } else { 4 });
                    }
                }
                return 0;
            }
            WM_QUERYENDSESSION => return save_before_exit() as isize,
            WM_TIMER if w == autosave::DUE => {
                autosave::request();
                return 1;
            }
            autosave::COMPLETE => {
                autosave::finish(w);
                return 1;
            }
            WM_TIMER if w == autosave::POLL => {
                autosave::poll();
                return 1;
            }
            WM_CLOSE => {
                action(h, 7);
                return 0;
            }
            WM_APP if matches!(w, 1 | 4 | 5 | 7) => {
                action(h, w as i32);
                return 0;
            }
            _ => {}
        }
    } else if V.with_borrow(|v| v.iter().any(|r| r.hw == h)) {
        match msg {
            WM_DROPFILES => {
                files::drop_files(h, w as HDROP);
                return 0;
            }
            WM_TIMER if w == files::TIMER => {
                files::tick(h);
                return 0;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE | WM_CAPTURECHANGED
                if !files::active(h)
                    && panels::mouse(h, msg, l as i16 as i32, (l >> 16) as i16 as i32) =>
            {
                return 0
            }
            WM_WINDOWPOSCHANGED if l != 0 => {
                let flags = (*(l as *const WINDOWPOS)).flags;
                if flags & SWP_HIDEWINDOW != 0 {
                    files::suspend(h);
                    with(h, |v| {
                        v.hidden = true;
                        v.cache = None;
                        v.source = None;
                        v.resizing = false;
                    });
                    frame::clear(h);
                } else if flags & SWP_SHOWWINDOW != 0 && with(h, |v| std::mem::take(&mut v.hidden))
                {
                    if files::active(h) {
                        files::start(h);
                    }
                    theme::restore_backdrop(h);
                    frame::refresh(h);
                    InvalidateRect(h, null(), 0);
                }
            }
            WM_ENTERSIZEMOVE => {
                let drag = display::Drag::begin(h);
                with(h, |v| {
                    v.resizing = true;
                    v.drag = drag;
                });
                return 0;
            }
            WM_MOVING => with(h, |v| v.drag.mark_move()),
            WM_EXITSIZEMOVE | WM_DISPLAYCHANGE => {
                let (refresh, drag) = with(h, |v| {
                    v.resizing = false;
                    (v.source.take().is_some(), std::mem::take(&mut v.drag))
                });
                if msg == WM_EXITSIZEMOVE {
                    drag.finish(h);
                }
                display::position(h, None);
                if refresh {
                    render(h);
                }
                return 0;
            }
            WM_SETTINGCHANGE if w == SPI_SETWORKAREA as usize => {
                display::position(h, None);
                return 0;
            }
            WM_DPICHANGED if l != 0 => {
                display::resize(h, (w & 65535) as i32, *(l as *const RECT));
                return 0;
            }
            STUDIO => return exchange(h, w, l),
            WM_TIMER if w == 72 => {
                KillTimer(h, 72);
                render(h);
                return 0;
            }
            WM_TIMECHANGE => {
                render(h);
                return 0;
            }
            WM_MENUSELECT => {
                let id = if (w >> 16) & MF_POPUP as usize == 0 {
                    (w & 65535) as i32
                } else {
                    0
                };
                preview(h, id);
                return 0;
            }
            WM_MOUSEWHEEL if with(h, |v| v.editing) => {
                editor::preview_wheel(h, w, l);
                return 0;
            }
            WM_MOUSEWHEEL => {
                let up = (w >> 16) as i16 > 0;
                if files::active(h) {
                    let mut point = POINT {
                        x: l as i16 as i32,
                        y: (l >> 16) as i16 as i32,
                    };
                    ScreenToClient(h, &mut point);
                    if point.y >= header(h) && point.y < header(h) + px(files::STRIP) {
                        files::cycle(h, up);
                        return 0;
                    }
                } else if panels::wheel(h, l, up) {
                    render(h);
                    return 0;
                }
                with(h, |v| {
                    v.soft_start = 0;
                    v.scroll = if up {
                        v.scroll.saturating_sub(2)
                    } else {
                        v.scroll.saturating_add(2)
                    }
                });
                render(h);
                return 0;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if with(h, |v| v.editing) => {
                if let Some(id) = tool_at(h, l as i16 as i32, (l >> 16) as i16 as i32) {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(h);
                    with(h, |v| v.pressed_tool = Some(id));
                    tool_hover(h, Some(id));
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            WM_CAPTURECHANGED if with(h, |v| v.pressed_tool.take().is_some()) => {
                tool_hover(h, None);
                return 0;
            }
            WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
                hover(h, msg == WM_NCMOUSEMOVE);
                if with(h, |v| v.editing) {
                    let hit = if msg == WM_MOUSEMOVE {
                        tool_at(h, l as i16 as i32, (l >> 16) as i16 as i32)
                    } else {
                        None
                    };
                    tool_hover(h, hit);
                }
            }
            0x2a3 | 0x2a2 => {
                leave(h);
                tool_hover(h, None);
            }
            WM_ACTIVATE if w & 65535 == 0 && !files::editing(h) => {
                edit(h, false);
            }
            WM_LBUTTONUP if with(h, |v| v.editing) => {
                editor_click(h, l as i16 as i32, (l >> 16) as i16 as i32);
                return 0;
            }
            WM_LBUTTONUP if (l >> 16) as i16 as i32 > header(h) => {
                if files::active(h) {
                    files::click(h, l as i16 as i32, (l >> 16) as i16 as i32);
                    return 0;
                }
                if panels::active(h) {
                    panels::click_cell(h, l as i16 as i32, (l >> 16) as i16 as i32);
                    return 0;
                }
                click(h, l as i16 as i32, (l >> 16) as i16 as i32);
                return 0;
            }
            WM_PAINT => {
                paint(h);
                return 0;
            }
            WM_CTLCOLOREDIT => {
                let (bg, fg, _) = colors(h);
                SetBkColor(w as HDC, rgb(bg));
                SetTextColor(w as HDC, rgb(fg));
                return with(h, |v| v.brush) as isize;
            }
            WM_COMMAND if w >> 16 == 0x300 && l as HWND == with(h, |v| v.edit) => {
                if files::editing(h) {
                    files::changed(h);
                } else {
                    dirty();
                }
                editor::invalidate_preview(h);
                return 0;
            }
            WM_SIZE | WM_MOVE if IsIconic(h) == 0 => {
                let mut r = zeroed();
                GetWindowRect(h, &mut r);
                with(h, |v| {
                    v.n.x = r.left;
                    v.n.y = r.top;
                    v.n.width = r.right - r.left;
                    if !v.n.fold {
                        v.n.height = r.bottom - r.top;
                    }
                });
                if msg == WM_SIZE {
                    frame::refresh(h);
                    layout(h);
                    render(h);
                } else {
                    frame::follow(h);
                }
                dirty();
                return 0;
            }
            WM_GETMINMAXINFO => {
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: px(220),
                    y: if with(h, |v| v.n.fold) {
                        header(h)
                    } else {
                        px(120)
                    },
                };
                return 0;
            }
            WM_NCHITTEST => {
                let mut p = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                ScreenToClient(h, &mut p);
                let r = rect(h);
                let x = r.right - p.x;
                let (fold, depth) = with(h, |v| {
                    (
                        v.n.fold,
                        if v.editing && v.input_frame.is_null() {
                            0
                        } else {
                            v.n.style.as_ref().unwrap().depth
                        },
                    )
                });
                if let Some(edge) = display::grip(p, r.right, r.bottom, fold, depth) {
                    return edge as isize;
                }
                if with(h, |v| v.editing) {
                    if p.y < header(h) && x > px(72) && with(h, |v| v.title_edit.is_null()) {
                        return HTCAPTION as isize;
                    }
                    return HTCLIENT as isize;
                }
                if p.y < header(h) && (x > px(112) || hidden(h)) {
                    return HTCAPTION as isize;
                }
                return HTCLIENT as isize;
            }
            WM_NCLBUTTONDBLCLK if w == HTCAPTION as usize => {
                let mut pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                ScreenToClient(h, &mut pt);
                action(h, if pt.x <= px(31) { 3 } else { 47 });
                return 0;
            }
            WM_CONTEXTMENU if files::editing(h) => {
                menu(h);
                return 0;
            }
            WM_NCRBUTTONUP | WM_RBUTTONUP => {
                if msg == WM_RBUTTONUP && !files::active(h) {
                    panels::focus(h, l as i16 as i32, (l >> 16) as i16 as i32);
                }
                menu(h);
                return 0;
            }
            WM_LBUTTONUP if (l >> 16) as i16 as i32 <= header(h) => {
                let x = rect(h).right - l as i16 as i32;
                if hidden(h) {
                    return 0;
                }
                let x = if reversed(h) && x >= px(39) && x <= px(112) {
                    if x < px(76) {
                        px(55)
                    } else {
                        px(92)
                    }
                } else {
                    x
                };
                if x < px(39) {
                    menu(h);
                } else if x < px(76) {
                    action(h, 1);
                } else if x <= px(112) {
                    action(h, 2);
                }
                return 0;
            }
            WM_APP if matches!(w,1..=3|10..=15|20..=24|30..=38|140) => {
                action(h, w as i32);
                return 0;
            }
            WM_CLOSE => {
                edit(h, false);
                if !files::editing(h) {
                    ShowWindow(h, SW_HIDE);
                }
                return 0;
            }
            WM_QUERYENDSESSION => return save_before_exit() as isize,
            _ => {}
        }
    }
    DefWindowProcW(h, msg, w, l)
}
