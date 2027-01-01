// Included only in isolated QA builds. Capture client buffers, never the desktop.
unsafe fn qa_capture(dc: HDC, w: i32, height: i32, child: HWND, name: &str) {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut data = nil();
    let frame = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, nil(), 0);
    assert!(!frame.is_null());
    let copy = CreateCompatibleDC(dc);
    let old = SelectObject(copy, frame);
    BitBlt(copy, 0, 0, w, height, dc, 0, 0, SRCCOPY);
    if !child.is_null() && IsWindowVisible(child) != 0 {
        let mut pt = POINT { x: 0, y: 0 };
        MapWindowPoints(child, GetParent(child), &mut pt, 1);
        let saved = SaveDC(copy);
        SetViewportOrgEx(copy, pt.x, pt.y, nil());
        SendMessageW(child, WM_PRINTCLIENT, copy as usize, 4);
        RestoreDC(copy, saved);
    }
    GdiFlush();
    if name == "editor.bin" {
        // Rejoin the actual owned perimeter buffer with the native HWND's
        // client clip. No desktop pixels, caret, IME or DWM effects are captured.
        let owner = GetParent(child);
        assert!(!with(owner, |v| v.input_frame).is_null());
        let edge = fs::read(path().with_file_name("outline.bin")).unwrap();
        assert_eq!(edge.len(), (w * height * 4) as usize);
        let rgn = CreateRectRgn(0, 0, 0, 0);
        assert!(GetWindowRgn(owner,rgn) > 0);
        let pixels = std::slice::from_raw_parts_mut(data.cast::<u32>(), (w*height) as usize);
        for (i, pixel) in pixels.iter_mut().enumerate() {
            if PtInRegion(rgn, i as i32 % w, i as i32 / w) != 0 {
                *pixel |= 0xff000000;
            } else {
                *pixel = u32::from_le_bytes(edge[i*4..i*4+4].try_into().unwrap());
            }
        }
        DeleteObject(rgn);
    }
    let bytes = std::slice::from_raw_parts(data.cast::<u8>(), (w * height * 4) as usize);
    let mut buf = Vec::from(w.to_le_bytes());
    buf.extend(height.to_le_bytes());
    buf.extend(bytes);
    fs::write(path().with_file_name(name), buf).unwrap();
    SelectObject(copy, old);
    DeleteDC(copy);
    DeleteObject(frame);
}

unsafe fn qa_showcase(h: HWND, op: isize) -> isize {
    let _scale = display::window(h);
    match op {
        250 => search(HOST.get()),
        251 => switcher(HOST.get()),
        252 => close(),
        254 | 255 => {
            if op == 254 { ShowWindow(h, SW_HIDE); }
            search(HOST.get());
            let Some(p) = current() else { return 0 };
            SetWindowTextW(p.search, if op == 254 { w!("生活") } else { w!("未找到的标题") });
            if op == 254 {
                CURRENT.with_borrow_mut(|menu| menu.as_mut().unwrap().selected = NOTE);
            }
        }
        253 => {
            if !files::begin_edit(h) {
                return 0;
            }
            let r = rect(h);
            let dc = CreateCompatibleDC(nil());
            let screen = GetDC(h);
            let bmp = CreateCompatibleBitmap(screen, r.right, r.bottom);
            ReleaseDC(h, screen);
            let old = SelectObject(dc, bmp);
            theme::editor::draw_editor(h, dc, r);
            qa_capture(dc, r.right, r.bottom, with(h, |v| v.edit), "editor.bin");
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            theme::edit(h, false);
        }
        _ => return 0,
    }
    if matches!(op, 250 | 251 | 254 | 255) {
        let Some(p) = current() else { return 0 };
        let _menu_scale = display::window(p.h);
        InvalidateRect(p.h, null(), 0);
        paint_popup(&p);
    }
    1
}
