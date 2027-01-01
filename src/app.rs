//! Application lifecycle and persistence orchestration.
//!
//! Window rendering and input remain in the existing modules. This boundary
//! owns the process-level paths, dirty state, snapshots, and save barriers so
//! those concerns do not stay mixed into the Win32 message entry point.

use super::*;

pub(crate) fn path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("LeafNote2")
        .join("notes.json")
}

pub(crate) fn startup() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap())
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup\轻笺主题版.lnk")
}

pub(crate) unsafe fn warn(s: &str) {
    MessageBoxW(nil(), wide(s).as_ptr(), w!("轻笺"), MB_ICONWARNING);
}

pub(crate) unsafe fn dirty() {
    autosave::changed();
    if !PENDING.replace(true) {
        for h in handles() {
            if with(h, |v| v.editing) {
                InvalidateRect(h, null(), 0);
            }
        }
    }
    if SetTimer(HOST.get(), autosave::DUE, 400, None) == 0 {
        autosave::request();
    }
}

pub(crate) unsafe fn contents(e: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(e) as usize + 1];
    let len = GetWindowTextW(e, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..len as usize])
}

pub(crate) unsafe fn save_before_exit() -> bool {
    for h in handles() {
        if files::busy(h) {
            return false;
        }
        title_end(h, true);
        if files::editing(h) {
            theme::edit(h, false);
            if files::editing(h) {
                return false;
            }
        }
    }
    save()
}

pub(crate) unsafe fn snapshot() -> Vec<Note> {
    let mut notes = vec![];
    for h in handles() {
        let e = with(h, |v| v.edit);
        let value = contents(e);
        let n = with(h, |v| panels::snapshot(v, value));
        notes.push(n);
    }
    notes
}

// Migration and exit are barriers. Never race the last background write.
pub(crate) unsafe fn save() -> bool {
    KillTimer(HOST.get(), autosave::DUE);
    autosave::drain();
    let ok = storage::save(&path(), &snapshot()).is_ok();
    saved(ok);
    ok
}

pub(crate) unsafe fn saved(ok: bool) {
    PENDING.set(!ok);
    let first_failure = !FAILED.replace(!ok) && !ok;
    for h in handles() {
        if with(h, |v| v.editing) {
            InvalidateRect(h, null(), 0);
        }
    }
    if !ok {
        SetTimer(HOST.get(), autosave::DUE, 5000, None);
    }
    if first_failure {
        warn("保存失败，便签仍在内存中。请勿强制退出。检查磁盘空间、目录权限及文件占用，程序会自动重试。");
    }
}

pub(crate) fn run() {
    unsafe {
        if cfg!(feature = "creator") {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        } else if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        }
        DPI.set(GetDpiForSystem() as i32);
        #[cfg(feature = "creator")]
        if cfg!(feature = "creator") {
            std::process::exit(if creator::run().is_some() { 0 } else { 1 });
        }
        let mutex = CreateMutexW(null(), 0, w!("Local\\LeafNote.Main.2"));
        if mutex.is_null() {
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(CLASS, w!("LeafNoteHost"));
            if !h.is_null() {
                PostMessageW(h, WM_APP, 4, 0);
            }
            return;
        }
        let p = path();
        if fs::create_dir_all(p.parent().unwrap()).is_err() {
            warn("无法创建存储目录");
            return;
        }
        let old = p
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("LeafNote/notes.json");
        let storage::Loaded { notes, migrate } = match storage::load(&p, &old, recovery_choice) {
            Ok(Some(loaded)) => loaded,
            Ok(None) => return,
            Err(e) => {
                warn(&format!("无法安全读取或恢复便签，已停止启动。请先复制 %LOCALAPPDATA%\\LeafNote2 整个目录，再检查文件和权限。\n{}",e));
                return;
            }
        };
        LoadLibraryW(w!("Msftedit.dll"));
        let inst = GetModuleHandleW(null());
        let cls = WNDCLASSW {
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procwin),
            hInstance: inst,
            hCursor: LoadCursorW(nil(), IDC_ARROW),
            lpszClassName: CLASS,
            ..zeroed()
        };
        RegisterClassW(&cls);
        popup::register(inst);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("LeafNoteHost"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            nil(),
            nil(),
            inst,
            null(),
        );
        if h.is_null() {
            warn("初始化失败");
            return;
        }
        HOST.set(h);
        hotkeys::load(h);
        TASK.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        tray();
        if notes.is_empty() {
            add(None);
        } else {
            let mut notes = notes;
            let scoped = workspace::startup(&mut notes);
            for n in notes {
                let hide = scoped && !n.in_workspace;
                add_inner(Some(n), hide);
            }
        }
        if migrate {
            save();
        }
        let mut m = zeroed();
        while GetMessageW(&mut m, nil(), 0, 0) > 0 {
            let _scale = display::window(m.hwnd);
            if m.message == WM_KEYDOWN && input::composing(m.hwnd) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
                continue;
            }
            if popup::keys(&m) {
                continue;
            }
            if m.message == WM_KEYDOWN {
                let h = if handles().contains(&m.hwnd) {
                    m.hwnd
                } else {
                    GetParent(m.hwnd)
                };
                if handles().contains(&h) {
                    let ctrl = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17) < 0;
                    if m.hwnd == with(h, |v| v.edit)
                        && ((ctrl && m.wParam == 86)
                            || (m.wParam == 45
                                && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                                    16,
                                ) < 0))
                    {
                        // EM_PASTESPECIAL, CF_UNICODETEXT
                        SendMessageW(m.hwnd, WM_USER + 64, 13, 0);
                        continue;
                    }
                    if with(h, |v| !v.title_edit.is_null()) {
                        if matches!(m.wParam, 13 | 27) {
                            title_end(h, m.wParam == 13);
                            continue;
                        }
                    }
                    if ctrl && m.wParam == 13 {
                        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
                        if input::finish_key(
                            h,
                            m.hwnd,
                            GetKeyState(16) < 0,
                            GetKeyState(18) < 0,
                            m.lParam,
                        ) {
                            continue;
                        }
                    }
                    if ctrl && m.wParam == 83 && files::active(h) {
                        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
                        if m.lParam & (1 << 30) == 0 && GetKeyState(18) >= 0 {
                            if GetKeyState(16) < 0 {
                                files::save_as(h);
                            } else if files::editing(h) {
                                edit(h, false);
                            }
                        }
                        continue;
                    }
                    if ctrl && m.wParam == 9 && files::linked(h) {
                        if m.lParam & (1 << 30) != 0 {
                            continue;
                        }
                        files::cycle(
                            h,
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0,
                        );
                        continue;
                    }
                    let markdown = files::editing(h) || with(h, |v| v.editing && v.n.markdown);
                    if ctrl
                        && m.wParam == 80
                        && m.hwnd == with(h, |v| v.edit)
                        && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0
                        && editor::preview_available(h)
                    {
                        if m.lParam & (1 << 30) == 0 {
                            editor::toggle_preview(h);
                        }
                        continue;
                    }
                    if markdown
                        && m.hwnd == with(h, |v| v.edit)
                        && input::markdown_key(
                            m.hwnd,
                            m.wParam,
                            ctrl,
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0,
                            m.lParam,
                        )
                    {
                        continue;
                    }
                    if input::repeat_command(m.wParam, ctrl, markdown, m.lParam) {
                        continue;
                    }
                    if ctrl && markdown && matches!(m.wParam, 66 | 73) {
                        format_selection(h, if m.wParam == 66 { 0 } else { 1 });
                        continue;
                    }
                    let id = match m.wParam {
                        113 => 47,
                        78 if ctrl => 1,
                        76 if ctrl && !files::active(h) => {
                            edit(h, false);
                            popup::layouts(h);
                            continue;
                        }
                        69 if ctrl => 150,
                        68 if ctrl => 43,
                        77 if ctrl => 140,
                        _ => 0,
                    };
                    if id != 0 {
                        if !files::editing(h) {
                            edit(h, false);
                        }
                        action(h, id);
                        continue;
                    }
                }
            }
            if m.message == WM_KEYDOWN && m.wParam == 27 {
                let h = GetParent(m.hwnd);
                if handles().contains(&h) {
                    if files::editing(h) {
                        if m.lParam & (1 << 30) == 0 {
                            files::discard(h);
                        }
                    } else {
                        edit(h, false);
                    }
                    continue;
                }
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
