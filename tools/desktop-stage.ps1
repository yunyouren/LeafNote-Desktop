# Staged by qa.ps1 for a real, non-input desktop only.
# Keep normal focus, input, file pickers, prompts, positioning and UI.
# Do not register a tray icon, a taskbar hook or global keyboard shortcuts.
Edit-Stage src/app.rs 'hotkeys::load(h);' 'let _ = hotkeys::load;'
Edit-Stage src/app.rs 'TASK.set(RegisterWindowMessageW(w!("TaskbarCreated")));' ''
Edit-Stage src/app.rs '        tray();' '        let _ = tray;'
Edit-Stage src/app.rs 'std::env::var_os("LOCALAPPDATA")' 'std::env::var_os("LEAF_QA_ROOT")'
Edit-Stage src/app.rs 'std::env::var_os("APPDATA")' 'std::env::var_os("LEAF_QA_ROOT")'
Edit-Stage src/theme.rs 'd.Flags = OFN_EXPLORER' 'let folder=wide(path().parent().unwrap().to_str().unwrap());d.lpstrInitialDir=folder.as_ptr();d.Flags = OFN_DONTADDTORECENT | OFN_EXPLORER'
Edit-Stage src/theme/files.rs 'd.Flags = OFN_EXPLORER' 'let folder=wide(crate::path().parent().unwrap().to_str().unwrap());d.lpstrInitialDir=folder.as_ptr();d.Flags = OFN_DONTADDTORECENT | OFN_EXPLORER'
Edit-Stage src/theme/files.rs '    selected: Option<usize>,' '    pub(crate) selected: Option<usize>,'
if($Mode -eq 'previewlab'){
    # A clipped HWND parked outside the monitor gets an empty update
    # region even after a successful InvalidateRect. Test it on-screen on
    # the separate desktop, with the production region and focus intact.
    Copy-Item "$PSScriptRoot/text-lab/editor.rs" "$run/src/theme/editorlab.rs"
    Edit-Stage src/theme.rs 'mod layers;' 'mod layers;#[allow(dead_code)] pub(crate) mod editorlab;'
    Edit-Stage src/platform/windows.rs 'STUDIO => return exchange' 'WM_APP if w==515=>return theme::editorlab::preview_check(h), STUDIO => return exchange'
}
# Only the QA thread's logical modifier state changes. No global input.
$probe=@'
        WM_APP if w==590=>{
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetKeyboardState;
            let mut state=[0u8;256];
            if l&1!=0 {state[17]=128;}
            if l&2!=0 {state[16]=128;}
            return SetKeyboardState(state.as_ptr()) as isize;
        }
        WM_APP if w==591=>return input::composing(l as HWND) as isize,
        WM_APP if w==592=>return with(l as HWND,|v|v.input_frame) as isize,
        WM_APP if w==593=>return with(l as HWND,|v|v.n.files.selected.map_or(-1, |i|i as isize)),
        WM_APP if w==594=>return files::readable(l as HWND) as isize,
        WM_APP if w==596=>return files::locked(l as HWND) as isize,
        WM_APP if w==595=>return handles().first().copied().unwrap_or(nil()) as isize,
'@
Edit-Stage src/platform/windows.rs '            WM_HOTKEY => {' ($probe+[Environment]::NewLine+"            WM_HOTKEY => {")
