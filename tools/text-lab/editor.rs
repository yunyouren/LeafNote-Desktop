// Linked only into a temporary test build. Capture the native child client area.
use super::*;
pub unsafe fn capture(h: HWND) -> isize {
    let e = with(h, |v| v.edit);
    if IsWindowVisible(e) == 0 {
        return 0;
    }
    let r = rect(e);
    let (w, h) = (r.right, r.bottom);
    if w <= 0 || h <= 0 {
        return 0;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = nil();
    let bm = CreateDIBSection(nil(), &info, DIB_RGB_COLORS, &mut bits, nil(), 0);
    if bm.is_null() {
        return 0;
    }
    let dc = CreateCompatibleDC(nil());
    let old = SelectObject(dc, bm);
    SendMessageW(e, WM_PRINTCLIENT, dc as usize, 4);
    GdiFlush();
    let data = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
    let mut file = Vec::from(w.to_le_bytes());
    file.extend(h.to_le_bytes());
    file.extend(data);
    fs::write(path().with_file_name("editor.bin"), file).unwrap();
    SelectObject(dc, old);
    DeleteObject(bm);
    DeleteDC(dc);
    let mut cf = [0u32; 29];
    cf[0] = 116;
    SendMessageW(e, WM_USER + 58, 1, cf.as_mut_ptr() as isize);
    let name = std::slice::from_raw_parts(cf.as_ptr().cast::<u16>().add(13), 32);
    let face = String::from_utf16_lossy(name)
        .trim_end_matches('\0')
        .to_string();
    fs::write(
        path().with_file_name("font.txt"),
        format!("{face},{}", cf[3]),
    )
    .unwrap();
    1
}

pub unsafe fn scale(h: HWND, dpi: i32) -> isize {
    if !matches!(dpi, 96 | 120 | 144 | 168 | 192) {
        return 0;
    }
    let r = RECT {
        left: -20000,
        top: -20000,
        right: -20000 + 384 * dpi / 96,
        bottom: -20000 + 220 * dpi / 96,
    };
    display::resize(h, dpi, r);
    if rect(h).right != r.right - r.left || rect(h).bottom != r.bottom - r.top {
        return 0;
    }
    with(h, |v| v.dpi) as isize
}

// Exercise both rendering modes without keyboard input, focus or real user notes.
pub unsafe fn transition(h: HWND) -> isize {
    let e = with(h, |v| v.edit);
    for cycle in 0..6 {
        let mut alpha = 0u8;
        let mut flags = 0u32;
        if GetLayeredWindowAttributes(h, nil(), &mut alpha, &mut flags) == 0
            || flags & LWA_ALPHA == 0
            || alpha != 214
        {
            return -1;
        }
        let mut child = RECT::default();
        let mut window = RECT::default();
        GetWindowRect(e, &mut child);
        GetWindowRect(h, &mut window);
        if child.top - window.top != px(44) + px(64) || child.left - window.left != px(16) {
            return -2;
        }
        if cycle == 0 {
            SendMessageW(e, 0xb6, 0, 4);
        }
        let first = SendMessageW(e, 0xce, 0, 0);
        if first != 4 {
            return -3;
        }
        edit(h, false);
        if with(h, |v| v.failed || v.editing || v.scroll != 4) {
            return -4;
        }
        if GetWindowLongW(h, GWL_EXSTYLE) & WS_EX_LAYERED as i32 == 0 {
            return -5;
        }
        click(h, px(30), px(44) + px(64) + px(6));
        if !with(h, |v| v.editing) {
            return -6;
        }
        let pos = SendMessageW(e, 0xb0, 0, 0) & 65535;
        if pos < SendMessageW(e, 0xbb, 4, 0) || pos >= SendMessageW(e, 0xbb, 5, 0) {
            return -7;
        }
    }
    // Simulate scale transitions in the note dispatch scope, without changing Windows.
    for dpi in [96, 120, 144, 168, 192] {
        let _scale = display::enter(dpi);
        if scale(h, dpi) != dpi as isize {
            return -8;
        }
        let mut child = RECT::default();
        let mut window = RECT::default();
        GetWindowRect(e, &mut child);
        GetWindowRect(h, &mut window);
        if child.top - window.top != px(44) + px(64)
            || child.left - window.left != px(16)
            || child.bottom > window.bottom
            || child.right > window.right
        {
            return -9;
        }
        edit(h, false);
        if with(h, |v| v.failed) {
            return -10;
        }
        with(h, |v| v.scroll = 4);
        render(h);
        click(h, px(30), px(44) + px(64) + px(6));
        let pos = SendMessageW(e, 0xb0, 0, 0) & 65535;
        if pos < SendMessageW(e, 0xbb, 4, 0) || pos >= SendMessageW(e, 0xbb, 5, 0) {
            return -(dpi as isize);
        }
    }
    1
}

// Record only synthetic reading frames from the isolated editorlab process.
pub fn reading(w: i32, height: i32, pixels: &[u32]) {
    let mut buf = Vec::with_capacity(8 + pixels.len() * 4);
    buf.extend(w.to_le_bytes());
    buf.extend(height.to_le_bytes());
    for pixel in pixels {
        buf.extend(pixel.to_le_bytes());
    }
    fs::write(path().with_file_name("reading.bin"), buf).unwrap();
}

// Exercise the real size messages on an isolated, non-activating window.
pub unsafe fn geometry(h: HWND) -> isize {
    let r = rect(h);
    let dpi = with(h, |v| v.dpi);
    let mut screen = RECT::default();
    GetWindowRect(h, &mut screen);
    if screen.left >= -15000 || screen.top >= -15000 {
        return -1;
    }
    let hit = |x: i32, y: i32| {
        let point = ((screen.left + x) & 65535) | ((screen.top + y) << 16);
        SendMessageW(h, WM_NCHITTEST, 0, point as isize) as u32
    };
    if hit(px(10), px(10)) != HTTOPLEFT || hit(px(60), px(16)) != HTCAPTION {
        return -2;
    }
    action(h, 3);
    if rect(h).bottom != header(h) || hit(px(3), px(16)) != HTLEFT {
        return -3;
    }
    let width = r.right + px(42);
    display::position(h, Some((width, header(h))));
    if with(h, |v| v.n.width != width || v.n.height != r.bottom) {
        return -4;
    }
    for next in [96, 144, 168, 192, 120, 96, dpi] {
        let _scale = display::enter(next);
        let mut target = screen;
        target.right = target.left + px(310);
        display::resize(h, next, target);
        if rect(h).bottom != header(h) || with(h, |v| v.failed) {
            return -5;
        }
    }
    action(h, 3);
    if rect(h).bottom != r.bottom || with(h, |v| v.n.fold || v.failed) {
        return -6;
    }
    display::position(h, Some((r.right, r.bottom)));
    for _ in 0..3 {
        action(h, 3);
        action(h, 3);
        if rect(h).right != r.right || rect(h).bottom != r.bottom {
            return -7;
        }
    }
    1
}

// Isolated captures pair the layered reading frame with the RichEdit client.
// The synthetic DPI scopes exercise application geometry without changing the monitor.
pub unsafe fn visual_matrix(h: HWND) -> isize {
    let dir = path().with_file_name("visual");
    fs::create_dir(&dir).unwrap();
    let e = with(h, |v| v.edit);
    let s = style(h);
    let mut last_font = 0;
    let markdown = with(h, |v| v.n.markdown);
    let logical_width = if markdown || s.layout != 0 { 260 } else { 300 };
    for dpi in [96, 120, 144, 168, 192] {
        let _scope = display::enter(dpi);
        let frame = RECT {
            left: -20000,
            top: -20000,
            right: -20000 + px(logical_width),
            bottom: -20000 + px(170),
        };
        display::resize(h, dpi, frame);
        let (width, height) = (px(logical_width), px(170));
        with(h, |v| {
            v.scroll = 0;
            v.soft_start = 0;
        });
        render(h);
        let reading_path = path().with_file_name("reading.bin");
        let reading = fs::read(&reading_path).unwrap();
        if !frame_size(&reading, width, height) {
            return -(dpi as isize * 10 + 1);
        }
        let pixel = |x: i32, y: i32| reading[8 + ((y * width + x) * 4) as usize + 3];
        let corner = (0..px(24)).flat_map(|y| (0..px(24)).map(move |x| pixel(x, y)));
        let interior = pixel(width / 2, height / 2);
        if pixel(0, 0) != 0
            || interior < 200
            || !corner
                .into_iter()
                .any(|alpha| alpha > 0 && alpha < interior)
        {
            return -(dpi as isize * 10 + 8);
        }

        let top = px(s.bar + 8) + layers::extra(&s, height);
        let first_line = usize::from(markdown); // The Markdown title is drawn in the header.
        let x = px(s.pad + 32);
        let y = top + px(6);
        click(h, x, y);
        let selection = SendMessageW(e, 0xb0, 0, 0);
        let caret = selection & 65535;
        let line_start = SendMessageW(e, 0xbb, first_line, 0);
        let line_end = SendMessageW(e, 0xbb, first_line + 1, 0) - 1;
        if caret <= line_start || caret > line_end || caret != selection >> 16 {
            return -(dpi as isize * 10 + 2);
        }
        if !markdown {
            edit(h, false);
            click(h, width - px(s.pad + 2), y);
            let end_selection = SendMessageW(e, 0xb0, 0, 0);
            if end_selection != line_end | (line_end << 16) {
                return -(dpi as isize * 10 + 7);
            }
        }

        let (mut child, mut window) = (RECT::default(), RECT::default());
        GetWindowRect(e, &mut child);
        GetWindowRect(h, &mut window);
        let border = with(h,|v| v.input_frame);
        let mut outer = RECT::default();
        let region = CreateRectRgn(0,0,0,0);
        let aligned = !border.is_null() && IsWindowVisible(border)!=0
            && GetWindowRect(border,&mut outer)!=0 && EqualRect(&outer,&window)!=0
            && GetWindowRgn(h,region)>0 && PtInRegion(region,0,0)==0
            && PtInRegion(region,width/2,height/2)!=0;
        DeleteObject(region);
        if !aligned { return -(dpi as isize * 10 + 9); }
        if child.left - window.left != px(s.pad)
            || child.top - window.top != top
            || child.right > window.right
            || child.bottom > window.bottom
            || capture(h) != 1
        {
            return -(dpi as isize * 10 + 3);
        }
        let editor = fs::read(path().with_file_name("editor.bin")).unwrap();
        if !frame_size(&editor, child.right - child.left, child.bottom - child.top) {
            return -(dpi as isize * 10 + 4);
        }
        let font = fs::read_to_string(path().with_file_name("font.txt")).unwrap();
        let (face, size) = font.rsplit_once(',').unwrap();
        let size = size.parse::<u32>().unwrap();
        if face != s.face || size <= last_font {
            return -(dpi as isize * 10 + 5);
        }
        last_font = size;
        SendMessageW(e, 0xb6, 0, -SendMessageW(e, 0xce, 0, 0));
        edit(h, false);
        if IsWindow(border)!=0 || !with(h,|v| v.input_frame).is_null()
            || reading != fs::read(reading_path).unwrap() {
            return -(dpi as isize * 10 + 6);
        }
        fs::write(dir.join(format!("{dpi}-reading.bin")), reading).unwrap();
        fs::write(dir.join(format!("{dpi}-editor.bin")), editor).unwrap();
        fs::write(
            dir.join(format!("{dpi}.csv")),
            format!(
                "x,y,caret,font,twips\n{},{top},{caret},{face},{size}\n",
                px(s.pad)
            ),
        )
        .unwrap();
    }
    1
}

fn frame_size(frame: &[u8], width: i32, height: i32) -> bool {
    width > 0
        && height > 0
        && frame.len() == 8 + width as usize * height as usize * 4
        && frame[..4] == width.to_le_bytes()
        && frame[4..8] == height.to_le_bytes()
}

pub unsafe fn preview_check(h: HWND) -> isize {
    edit(h, true);
    let e = with(h, |v| v.edit);
    let r = rect(h);
    let full = rect(e).bottom;
    if with(h, |v| v.markdown_preview.is_some()) || !editor::preview_available(h) {
        return -1;
    }
    SendMessageW(e, 0xb1, 8, 12);
    let sel = SendMessageW(e, 0xb0, 0, 0);
    editor::toggle_preview(h);
    let split = rect(e).bottom;
    if split >= full || SendMessageW(e, 0xb0, 0, 0) != sel {
        return -2;
    }

    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = r.right;
    info.bmiHeader.biHeight = -r.bottom;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = nil();
    let bitmap = CreateDIBSection(nil(), &info, DIB_RGB_COLORS, &mut bits, nil(), 0);
    if bitmap.is_null() {
        return -3;
    }
    let dc = CreateCompatibleDC(nil());
    let old = SelectObject(dc, bitmap);
    let mut notified = false;
    for name in ["preview-before.bin", "preview-live.bin"] {
        editor::draw_editor(h, dc, r);
        let mut origin = POINT::default();
        MapWindowPoints(e, h, &mut origin, 1);
        let id = SaveDC(dc);
        SetViewportOrgEx(dc, origin.x, origin.y, nil());
        let child = rect(e);
        IntersectClipRect(dc, 0, 0, child.right, child.bottom);
        SendMessageW(e, WM_PRINTCLIENT, dc as usize, 4);
        RestoreDC(dc, id);
        GdiFlush();
        let pixels =
            std::slice::from_raw_parts(bits.cast::<u8>(), (r.right * r.bottom * 4) as usize);
        let mut bytes = Vec::from(r.right.to_le_bytes());
        bytes.extend(r.bottom.to_le_bytes());
        bytes.extend(pixels);
        fs::write(path().with_file_name(name), bytes).unwrap();
        if name == "preview-before.bin" {
            let source = contents(e);
            let from = source.find("整理笔记").unwrap();
            let start = source[..from].encode_utf16().filter(|u| *u != 13).count();
            SendMessageW(e, 0xb1, start, (start + 4) as isize);
            ValidateRect(h, null());
            SendMessageW(e, 0xc2, 1, wide("整理实验笔记").as_ptr() as isize);
            let mut update = RECT::default();
            notified =
                GetUpdateRect(h, &mut update, 0) != 0 && update.bottom > origin.y + child.bottom;
        }
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);

    if !notified {
        return -10;
    }
    let mut mouse = POINT {
        x: r.right / 2,
        y: r.bottom * 2 / 3,
    };
    ClientToScreen(h, &mut mouse);
    let l = ((mouse.x & 65535) | (mouse.y << 16)) as isize;
    let reading = with(h, |v| v.scroll);
    let source_row = SendMessageW(e, 0xce, 0, 0);
    SendMessageW(e, WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16, l);
    if with(h, |v| v.markdown_preview != Some(2) || v.scroll != reading)
        || SendMessageW(e, 0xce, 0, 0) != source_row
    {
        return -4;
    }
    SetWindowPos(
        h,
        nil(),
        0,
        0,
        r.right,
        px(120),
        SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE,
    );
    let mut mouse = POINT {
        x: px(40),
        y: px(90),
    };
    ClientToScreen(h, &mut mouse);
    let l = ((mouse.x & 65535) | (mouse.y << 16)) as isize;
    if editor::preview_wheel(h, 120 << 16, l) {
        return -5;
    }
    SetWindowPos(
        h,
        nil(),
        0,
        0,
        r.right,
        r.bottom,
        SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE,
    );
    if rect(e).bottom != split {
        return -6;
    }
    editor::toggle_preview(h);
    if rect(e).bottom != full {
        return -7;
    }
    edit(h, false);
    edit(h, true);
    if with(h, |v| v.markdown_preview.is_some()) {
        return -8;
    }
    panels::choose(h, 401);
    edit(h, true);
    if editor::preview_available(h) {
        return -9;
    }
    1
}
