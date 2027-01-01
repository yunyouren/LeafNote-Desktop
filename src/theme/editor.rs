use super::*;
const EDIT_FACE: &str = "Noto Sans SC Medium";

// GDI may silently map an unavailable family to an unrelated font.
unsafe fn exact_font(s: &Style, face: &str) -> Option<HFONT> {
    let mut edit = s.clone();
    edit.face = face.into();
    let f = typeface(&edit, edit.size, false, false);
    if f.is_null() {
        return None;
    }
    let dc = CreateCompatibleDC(nil());
    if !dc.is_null() {
        let old = SelectObject(dc, f);
        let mut name = [0u16; 32];
        let len = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr());
        SelectObject(dc, old);
        DeleteDC(dc);
        if len > 0
            && String::from_utf16_lossy(&name)
                .trim_end_matches('\0')
                .eq_ignore_ascii_case(face)
        {
            return Some(f);
        }
    }
    DeleteObject(f);
    None
}
pub unsafe fn smooth_available(s: &Style) -> bool {
    if let Some(f) = exact_font(s, EDIT_FACE) {
        DeleteObject(f);
        return true;
    }
    false
}
pub unsafe fn editor_font(s: &Style, enabled: bool) -> HFONT {
    if enabled {
        if let Some(f) = exact_font(s, EDIT_FACE) {
            return f;
        }
    }
    typeface(s, s.size, false, false)
}
#[test]
fn missing_editor_family_is_rejected() {
    unsafe {
        assert!(exact_font(&Style::paper(), "LeafNote Missing Font 83472").is_none());
    }
}

pub const QUICK: [u32; 5] = [0xfff1bd, 0xcceddc, 0xc7defe, 0xdfd8ff, 0x202a43];
pub fn quick(h: HWND) -> usize {
    let s = style(h);
    if s.kind == 3 && s.bg == QUICK[4] && s.end == 0x151e32 {
        return 4;
    }
    QUICK
        .iter()
        .position(|x| *x == s.bg && s.kind == 0)
        .unwrap_or(99)
}
pub fn dark(c: u32) -> bool {
    (c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114 < 143000
}
pub fn ink(bg: u32) -> u32 {
    if dark(bg) {
        0xf1f4fa
    } else {
        0x252934
    }
}
pub fn colors(h: HWND) -> (u32, u32, u32) {
    let s = style(h);
    let bg = if s.kind == 1 || s.opacity < 35 {
        if dark(s.ink) {
            0xf8f9fc
        } else {
            0x202c3c
        }
    } else if s.kind == 3 {
        mix(s.bg, s.end, 126)
    } else {
        s.bg
    };
    let fg = if dark(bg) == dark(s.ink) {
        ink(bg)
    } else {
        s.ink
    };
    let accent = tint(s.accent, if dark(bg) { 0xd6bcff } else { 0x6546be });
    (bg, fg, if dark(bg) == dark(accent) { fg } else { accent })
}
// The reading surface already contains its own antialiased corners and shadow.
// Asking DWM to round it again adds an opaque rectangular backing on some desktops.
pub(crate) unsafe fn reading_corners(h: HWND) {
    let pref = DWMWCP_DONOTROUND;
    DwmSetWindowAttribute(
        h,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        (&pref as *const i32).cast(),
        4,
    );
}
// Native input windows use the closest supported DWM corner preference.
pub unsafe fn corner_preference(h: HWND) {
    let pref: i32 = match style(h).radius {
        0 => 1,
        1..=6 => 3,
        _ => 2,
    };
    DwmSetWindowAttribute(h, 33, (&pref as *const i32).cast(), 4);
}
pub unsafe fn refresh_brush(h: HWND) {
    let brush = CreateSolidBrush(rgb(colors(h).0));
    let old = with(h, |v| std::mem::replace(&mut v.brush, brush));
    DeleteObject(old);
}
pub unsafe fn caption(h: HWND) -> String {
    if files::active(h) {
        return files::title(h);
    }
    if let Some(s) = panels::caption(h) {
        return s;
    }
    let (e, md, todo, title) = with(h, |v| (v.edit, v.n.markdown, v.n.todo, v.n.title.clone()));
    if !title.is_empty() {
        return title;
    }
    if md {
        if let Some(title) = markdown::heading(&contents(e)) {
            return markdown::plain(title);
        }
    }
    if todo { "待办清单" } else { "轻笺" }.into()
}
pub(super) unsafe fn clear_layer(h: HWND) {
    let ex = GetWindowLongW(h, GWL_EXSTYLE);
    if ex & WS_EX_LAYERED as i32 != 0 {
        SetWindowLongW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as i32));
    }
}

#[test]
fn native_input_opacity() {
    let mut s = Style::paper();
    for (opacity, expected) in [
        (0, 255),
        (34, 255),
        (35, 214),
        (84, 214),
        (90, 229),
        (100, 255),
    ] {
        s.opacity = opacity;
        assert_eq!(input_alpha(&s), expected);
    }
    s.kind = 1;
    s.opacity = 85;
    assert_eq!(input_alpha(&s), 255);
}
pub(super) fn input_alpha(s: &Style) -> u8 {
    // Native controls, selection and caret all share this alpha.
    if s.kind == 1 || s.opacity < 35 {
        255
    } else {
        (s.opacity.clamp(84, 100) as u32 * 255 / 100) as u8
    }
}
pub(super) unsafe fn begin_input(h: HWND) {
    let alpha = input_alpha(&style(h));
    clear_layer(h);
    if alpha < 255 {
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32,
        );
        if SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA) == 0 {
            clear_layer(h);
        }
    }
    frame::refresh(h);
}
pub unsafe fn title_start(h: HWND) {
    edit(h, false);
    let (e, md, custom, exists) = with(h, |v| {
        (
            v.edit,
            v.n.markdown,
            v.n.title.clone(),
            !v.title_edit.is_null(),
        )
    });
    if exists {
        return;
    }
    let text = contents(e);
    let auto = if !panels::active(h) && md && custom.is_empty() {
        markdown::heading(&text)
    } else {
        None
    };
    let t = CreateWindowExW(
        0,
        w!("EDIT"),
        wide(auto.unwrap_or(&custom)).as_ptr(),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        0,
        0,
        0,
        0,
        h,
        nil(),
        GetModuleHandleW(null()),
        null(),
    );
    if t.is_null() {
        return;
    }
    let s = style(h);
    let f = typeface(&s, s.title_size, true, false);
    with(h, |v| {
        v.title_edit = t;
        v.title_font = f;
        v.title_auto = auto.is_some();
        v.editing = true;
    });
    refresh_brush(h);
    begin_input(h);
    input::observe(t);
    SendMessageW(t, WM_SETFONT, f as usize, 1);
    SendMessageW(t, 0xc5, 4096, 0);
    SendMessageW(t, 0xb1, 0, -1);
    layout(h);
    SetForegroundWindow(h);
    SetFocus(t);
    InvalidateRect(h, null(), 1);
}
pub unsafe fn title_end(h: HWND, commit: bool) {
    let (t, e, auto, f) = with(h, |v| (v.title_edit, v.edit, v.title_auto, v.title_font));
    if t.is_null() {
        return;
    }
    let name = contents(t);
    with(h, |v| {
        v.title_edit = nil();
        v.title_font = nil();
    });
    DestroyWindow(t);
    DeleteObject(f);
    if commit {
        if auto {
            let text = contents(e);
            let rest = text.split_once('\n').map(|(_, r)| r).unwrap_or("");
            let value = if name.trim().is_empty() {
                rest.to_owned()
            } else if text.contains('\n') {
                format!("# {name}\r\n{rest}")
            } else {
                format!("# {name}")
            };
            if value != text {
                SendMessageW(e, 0xb1, 0, -1);
                SendMessageW(e, 0xc2, 0, wide(&value).as_ptr() as isize);
            }
        } else {
            with(h, |v| v.n.title = name);
        }
        dirty();
    }
    edit(h, false);
}
pub fn toolbar(h: HWND) -> i32 {
    let s = style(h);
    let height = rect_height(h);
    let extra = if files::editing(h) {
        px(files::STRIP)
    } else if panels::active(h) {
        0
    } else {
        layers::extra(&s, height)
    };
    // Keep four lines visible on short covers. Markdown still needs its controls.
    let compact = extra > 0
        && !files::editing(h)
        && !with(h, |v| v.n.markdown)
        && height - extra < px(s.bar + 8 + 4 * (s.size + s.gap) + 43);
    if compact || height - extra < px(s.bar + 8 + s.size + 48) {
        0
    } else {
        px(38)
    }
}
fn rect_height(h: HWND) -> i32 {
    unsafe { rect(h).bottom }
}
fn body_top(h: HWND, s: &Style, height: i32) -> i32 {
    px(s.bar + 8)
        + if files::editing(h) {
            px(files::STRIP)
        } else if panels::active(h) {
            0
        } else {
            layers::extra(s, height)
        }
}

pub(crate) fn preview_available(h: HWND) -> bool {
    files::editing(h)
        || with(h, |v| {
            v.editing && v.n.markdown && !v.n.todo && !v.n.fold && v.title_edit.is_null()
        }) && !panels::active(h)
}

unsafe fn preview_area(h: HWND) -> Option<RECT> {
    if with(h, |v| v.markdown_preview.is_none()) || !preview_available(h) {
        return None;
    }
    let r = rect(h);
    let s = style(h);
    let top = body_top(h, &s, r.bottom);
    let bottom = r.bottom - toolbar(h) - px(5);
    let height = bottom - top;
    if height < px(24 + 2 * (s.size + s.gap).max(62)) || r.right - 2 * px(s.pad) < px(140) {
        return None;
    }
    Some(RECT {
        left: px(s.pad),
        right: r.right - px(s.pad),
        top: top + (height - px(24)) / 2,
        bottom,
    })
}

pub(crate) unsafe fn toggle_preview(h: HWND) {
    if !preview_available(h) {
        return;
    }
    with(h, |v| {
        v.markdown_preview = if v.markdown_preview.is_some() {
            None
        } else {
            Some(0)
        };
    });
    layout(h);
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn invalidate_preview(h: HWND) {
    if let Some(area) = preview_area(h) {
        InvalidateRect(h, &area, 0);
    }
}

pub(crate) unsafe fn preview_wheel(h: HWND, w: usize, l: isize) -> bool {
    let Some(area) = preview_area(h) else {
        return false;
    };
    let mut point = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    ScreenToClient(h, &mut point);
    if PtInRect(&area, point) == 0 {
        return false;
    }
    let delta = (w >> 16) as i16;
    with(h, |v| {
        if let Some(row) = &mut v.markdown_preview {
            *row = if delta > 0 {
                row.saturating_sub(2)
            } else {
                row.saturating_add(2)
            };
        }
    });
    InvalidateRect(h, &area, 0);
    true
}

unsafe fn paint_preview(h: HWND, dc: HDC, area: RECT, s: &Style, bg: u32, fg: u32) {
    let line = mix(bg, fg, 45);
    let center = (area.left + area.right) / 2;
    let middle = area.top + px(12);
    for (left, right) in [(area.left, center - px(44)), (center + px(44), area.right)] {
        fill(
            dc,
            RECT {
                left,
                right,
                top: middle,
                bottom: middle + 1,
            },
            line,
        );
    }
    draw_text(
        dc,
        "实时预览",
        center - px(44),
        area.top,
        center + px(44),
        px(24),
        fg,
        DT_CENTER,
    );
    let pane = RECT {
        top: area.top + px(24),
        ..area
    };
    let paper = mix(bg, note_accent(s), 12);
    round(dc, pane, line, px(8));
    round(
        dc,
        RECT {
            left: pane.left + 1,
            top: pane.top + 1,
            right: pane.right - 1,
            bottom: pane.bottom - 1,
        },
        paper,
        px(7),
    );
    let left = pane.left + px(11);
    let right = pane.right - px(11);
    let top = pane.top + px(8);
    let bottom = pane.bottom - px(7);
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    IntersectClipRect(dc, left, top, right, bottom);
    let (e, row) = with(h, |v| (v.edit, v.markdown_preview.unwrap_or(0)));
    let text = contents(e);
    let mut style = s.clone();
    style.ink = fg;
    let mut boxes = Vec::new();
    let row = markdown::draw(
        h,
        dc,
        &style,
        &text,
        false,
        left,
        right,
        bottom,
        top,
        row,
        &mut Vec::new(),
        true,
        &mut boxes,
        &mut Vec::new(),
        Some(paper),
    );
    with(h, |v| v.markdown_preview = Some(row));
    for (x, y, checked) in boxes {
        let half = px(7);
        let x = x + px(8);
        let color = if checked { fg } else { mix(paper, fg, 190) };
        round(
            dc,
            RECT {
                left: x - half,
                top: y - half,
                right: x + half + 1,
                bottom: y + half + 1,
            },
            color,
            px(4),
        );
        if checked {
            draw_text(
                dc,
                "✓",
                x - half,
                y - half,
                x + half + 1,
                2 * half + 1,
                paper,
                DT_CENTER,
            );
        } else {
            round(
                dc,
                RECT {
                    left: x - half + 1,
                    top: y - half + 1,
                    right: x + half,
                    bottom: y + half,
                },
                paper,
                px(3),
            );
        }
    }
    RestoreDC(dc, saved);
}

pub unsafe fn layout(h: HWND) {
    let r = rect(h);
    let (e, t, fold, editing) = with(h, |v| (v.edit, v.title_edit, v.n.fold, v.editing));
    if !editing || fold || !t.is_null() {
        ShowWindow(e, SW_HIDE);
    }
    let s = style(h);
    let pad = px(s.pad);
    let y = body_top(h, &s, r.bottom);
    if !t.is_null() {
        MoveWindow(
            t,
            px(12),
            ((header(h) - px(s.title_size + 6)) / 2).max(0),
            r.right - px(88),
            px(s.title_size + 6),
            1,
        );
        ShowWindow(t, SW_SHOWNA);
    } else if editing && !fold {
        let bottom = preview_area(h).map_or(r.bottom - toolbar(h) - px(5), |area| area.top - px(4));
        MoveWindow(
            e,
            pad,
            y,
            (r.right - 2 * pad).max(10),
            (bottom - y).max(px(s.size + 4)),
            1,
        );
        ShowWindow(e, SW_SHOWNA);
    }
}
pub unsafe fn draw_text(
    dc: HDC,
    text: &str,
    x: i32,
    y: i32,
    right: i32,
    height: i32,
    color: u32,
    align: u32,
) {
    if right <= x || height <= 0 || text.is_empty() {
        return;
    }
    let area = RECT {
        left: x,
        top: y,
        right,
        bottom: y + height,
    };
    if GetMapMode(dc) == MM_TEXT
        && (RectVisible(dc, &area) == 0
            || paint_label(
                dc,
                GetCurrentObject(dc, OBJ_FONT as u32),
                None,
                text,
                area,
                color,
                align,
            ))
    {
        return;
    }
    SetTextColor(dc, rgb(color));
    label(
        dc,
        text,
        x,
        y,
        right,
        height,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align,
    );
}
pub unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let brush = CreateSolidBrush(rgb(c));
    FillRect(dc, &r, brush);
    DeleteObject(brush);
}
// Keep text at native resolution. Only the vector outline needs coverage sampling.
unsafe fn smooth_round(dc: HDC, r: RECT, c: u32, d: i32) -> bool {
    if !gdiplus_ready() {
        return false;
    }
    let (mut g, mut path, mut brush) = (nil(), nil(), nil());
    if gp::GdipCreateFromHDC(dc, &mut g) != 0 {
        return false;
    }
    let corners = [
        (r.left, r.top, 180.),
        (r.right - d, r.top, 270.),
        (r.right - d, r.bottom - d, 0.),
        (r.left, r.bottom - d, 90.),
    ];
    let ok = gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias8x8) == 0
        && gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf) == 0
        && gp::GdipCreatePath(gp::FillModeAlternate, &mut path) == 0
        && corners
            .into_iter()
            .all(|(x, y, start)| gp::GdipAddPathArcI(path, x, y, d, d, start, 90.) == 0)
        && gp::GdipClosePathFigure(path) == 0
        && gp::GdipCreateSolidFill(0xff000000 | c, &mut brush) == 0
        && gp::GdipFillPath(g, brush.cast(), path) == 0;
    if !brush.is_null() {
        gp::GdipDeleteBrush(brush.cast());
    }
    if !path.is_null() {
        gp::GdipDeletePath(path);
    }
    gp::GdipDeleteGraphics(g);
    ok
}
pub unsafe fn round(dc: HDC, r: RECT, c: u32, radius: i32) {
    let diameter = (radius * 2).min(r.right - r.left).min(r.bottom - r.top);
    if diameter > 0 && smooth_round(dc, r, c, diameter) {
        return;
    }
    // Fallback if GDI+ initialization or drawing fails.
    let b = CreateSolidBrush(rgb(c));
    let ob = SelectObject(dc, b);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(dc, pen);
    SelectObject(dc, ob);
    DeleteObject(b);
}
pub unsafe fn glyph(size: i32) -> HFONT {
    CreateFontW(
        -px(size),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        4,
        0,
        w!("Segoe MDL2 Assets"),
    )
}
fn status_inset(w: i32, pad: i32) -> i32 {
    px(pad).min((w - px(4) - 6 * step(w) - px(56)).max(px(3)))
}

fn step(w: i32) -> i32 {
    ((w - px(70)) / 6).clamp(px(24), px(36))
}
// Use the reading mask for small native labels and icons too. Leave actual
// edit controls, caret, IME and selection to the system.
unsafe fn paint_label(
    dest: HDC,
    head: HFONT,
    header: Option<&Style>,
    text: &str,
    area: RECT,
    fg: u32,
    align: u32,
) -> bool {
    let (w, bar) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || bar <= 0 {
        return false;
    }
    let Some((mask, bits, pitch)) = mask_surface(w, bar) else {
        return false;
    };
    let dc = CreateCompatibleDC(nil());
    if dc.is_null() {
        DeleteObject(mask);
        return false;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -bar;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut data = nil();
    let frame = CreateDIBSection(nil(), &info, DIB_RGB_COLORS, &mut data, nil(), 0);
    if frame.is_null() {
        DeleteDC(dc);
        DeleteObject(mask);
        return false;
    }
    let old = SelectObject(dc, mask);
    mask_scale(dc);
    SetBkMode(dc, 1);
    let orig = SelectObject(dc, head);
    let start = header.map_or(0, |s| {
        px(s.pad) + if s.decoration == 2 { 0 } else { px(17) }
    });
    SetTextColor(dc, 0xffffff);
    label(
        dc,
        text,
        start,
        0,
        w,
        bar,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align,
    );
    GdiFlush();
    SelectObject(dc, orig);
    SetMapMode(dc, MM_TEXT);
    SelectObject(dc, frame);
    let src = std::slice::from_raw_parts(bits, pitch * bar as usize * 4);
    let pixels = std::slice::from_raw_parts_mut(data.cast::<u32>(), (w * bar) as usize);
    resolve_mask(src, pitch, w as usize, pixels);
    for p in pixels.iter_mut() {
        let a = glyph_coverage(*p);
        *p = (a << 24) | mix(0, fg, a);
    }
    if let Some(s) = header {
        header_mark(s, px(s.pad), bar, note_accent(s), |x, y, c, a| {
            if x >= 0 && x < w && y >= 0 && y < bar {
                pixels[(y * w + x) as usize] = (a << 24) | mix(0, c, a);
            }
        });
    }
    let ok = GdiAlphaBlend(
        dest,
        area.left,
        area.top,
        w,
        bar,
        dc,
        0,
        0,
        w,
        bar,
        BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        },
    ) != 0;
    SelectObject(dc, old);
    DeleteObject(frame);
    DeleteObject(mask);
    DeleteDC(dc);
    ok
}
// Reuse the last reading cover during editing, including live resizing.
// The next reading pass decodes at the final size. No second image is retained.
unsafe fn paint_intro(h: HWND, dc: HDC, s: &Style, w: i32, height: i32, fg: u32) {
    let extra = layers::extra(s, height);
    if extra == 0 || panels::active(h) {
        return;
    }
    if s.layout == 4 {
        let font = typeface(s, s.size, false, false);
        let old = SelectObject(dc, font);
        SetTextColor(dc, rgb(tint(s.accent, fg)));
        layers::date(dc, s, px(s.pad), w, extra, &mut Vec::new());
        SelectObject(dc, old);
        DeleteObject(font);
        return;
    }
    let Some(image) = with(h, |v| v.cache.clone()) else {
        return;
    };
    let (top, rows) = image.cover_band;
    let (width, height) = image.size;
    if rows <= 0 || top + rows > height {
        return;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -rows;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    StretchDIBits(
        dc,
        0,
        px(s.bar),
        w,
        extra,
        0,
        0,
        width,
        rows,
        image.pixels[(top * width) as usize..].as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}
pub unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    draw_editor(h, dc, ps.rcPaint);
    EndPaint(h, &ps);
}
pub(super) unsafe fn draw_editor(h: HWND, dc: HDC, clip: RECT) {
    if with(h, |v| v.editing) {
        let r = rect(h);
        let w = r.right;
        let bar = header(h);
        let (bg, fg, control) = colors(h);
        let file = files::editing(h);
        let (title, md) = with(h, |v| (!v.title_edit.is_null(), file || v.n.markdown));
        let s = style(h);
        FillRect(dc, &r, with(h, |v| v.brush));
        let a = note_accent(&s);
        let header_bg = if s.bar_bg < AUTO {
            mix(bg, s.bar_bg, 180)
        } else {
            bg
        };
        let title_color = tint(s.title_ink, fg);
        let title_color = if dark(header_bg) == dark(title_color) {
            ink(header_bg)
        } else {
            title_color
        };
        if header_bg != bg {
            fill(
                dc,
                RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: bar,
                },
                header_bg,
            );
        }
        SetBkMode(dc, 1);
        if file && clip.top < bar + px(files::STRIP) {
            files::draw(h, dc, &s, w, bar, None);
        } else if !title && !file && clip.top < bar + layers::extra(&s, r.bottom) {
            paint_intro(h, dc, &s, w, r.bottom, fg);
        }
        let f = font(13);
        let head = typeface(&s, s.title_size, true, false);
        let orig = SelectObject(dc, head);
        if !title && clip.top < bar {
            let text = caption(h);
            let tools = s.tools == 0 || s.tools == 1 && with(h, |v| v.hover);
            let width = w - px(if tools && s.align != 0 { 112 } else { 76 });
            let align = match s.align {
                1 => DT_CENTER,
                2 => DT_RIGHT,
                _ => 0,
            };
            if !paint_label(
                dc,
                head,
                Some(&s),
                &text,
                RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: bar,
                },
                title_color,
                align,
            ) {
                let pad = px(s.pad);
                if s.decoration != 2 {
                    let half = if s.decoration == 1 { px(8) } else { px(6) };
                    let size = if s.decoration == 1 { px(3) } else { half * 2 };
                    round(
                        dc,
                        RECT {
                            left: pad,
                            top: bar / 2 - half,
                            right: pad + size,
                            bottom: bar / 2 + half,
                        },
                        a,
                        size / 2,
                    );
                }
                draw_text(
                    dc,
                    &text,
                    pad + if s.decoration == 2 { 0 } else { px(17) },
                    0,
                    width,
                    bar,
                    title_color,
                    align,
                );
            }
        }
        if let Some((mut stripe, color)) = layers::stripe(&s, r.bottom) {
            // Keep the native editor and the split-preview outline unobstructed.
            stripe.right = stripe.right.min(px(s.pad) - px(3));
            if stripe.right > stripe.left && clip.left < stripe.right {
                fill(dc, stripe, mix(bg, color, 238));
            }
        }
        SelectObject(dc, f);
        let (hot, pressed) = with(h, |v| (v.hot_tool, v.pressed_tool));
        let button = mix(
            header_bg,
            a,
            if hot == Some(6) && pressed == hot {
                126
            } else if hot == Some(6) {
                88
            } else if dark(header_bg) {
                56
            } else {
                46
            },
        );
        let warning = !file && FAILED.get() && !title && toolbar(h) == 0;
        let button_ink = if warning {
            if dark(button) {
                0xffb2ad
            } else {
                0x93162f
            }
        } else {
            mix(ink(button), a, 78)
        };
        let done = RECT {
            left: w - px(68),
            top: bar / 2 - px(12),
            right: w - px(8),
            bottom: bar / 2 + px(12),
        };
        round(dc, done, mix(header_bg, button_ink, 88), px(12));
        round(
            dc,
            RECT {
                left: done.left + 1,
                right: done.right - 1,
                top: done.top + 1,
                bottom: done.bottom - 1,
            },
            button,
            px(12) - 1,
        );
        if !warning {
            let mark = glyph(14);
            SelectObject(dc, mark);
            draw_text(
                dc,
                "\u{e73e}",
                done.left + px(6),
                0,
                done.left + px(22),
                bar,
                button_ink,
                DT_CENTER,
            );
            SelectObject(dc, f);
            DeleteObject(mark);
        }
        draw_text(
            dc,
            if warning {
                "未保存"
            } else if file {
                "保存"
            } else {
                "完成"
            },
            done.left + if warning { 0 } else { px(17) },
            0,
            done.right,
            bar,
            button_ink,
            DT_CENTER,
        );
        if let Some(area) = preview_area(h) {
            let source_top = body_top(h, &s, r.bottom);
            let source_bottom = area.top - px(4);
            if clip.bottom > source_top - px(3) && clip.top < source_bottom + px(3) {
                let source = RECT {
                    left: area.left - px(3),
                    top: source_top - px(3),
                    right: area.right + px(3),
                    bottom: source_bottom + px(3),
                };
                round(dc, source, mix(bg, fg, 45), px(8));
                round(
                    dc,
                    RECT {
                        left: source.left + 1,
                        top: source.top + 1,
                        right: source.right - 1,
                        bottom: source.bottom - 1,
                    },
                    bg,
                    px(7),
                );
            }
            if clip.bottom > area.top && clip.top < area.bottom {
                paint_preview(h, dc, area, &s, bg, fg);
            }
        }
        let line = mix(bg, mix(fg, a, 105), 56);
        if s.divider {
            fill(
                dc,
                RECT {
                    left: px(s.pad),
                    top: bar - 1,
                    right: w - px(s.pad),
                    bottom: bar,
                },
                mix(header_bg, title_color, 65),
            );
        }
        if title {
            if r.bottom > bar + px(34) {
                draw_text(
                    dc,
                    "Enter 确认    Esc 取消",
                    px(13),
                    bar + px(5),
                    w - px(12),
                    px(26),
                    mix(bg, fg, 185),
                    0,
                );
            }
        } else if toolbar(h) > 0 {
            let y = r.bottom - toolbar(h);
            fill(
                dc,
                RECT {
                    left: px(s.pad),
                    top: y,
                    right: w - px(s.pad),
                    bottom: y + 1,
                },
                line,
            );
            if md {
                let mut label = style(h);
                label.face = "Segoe UI".into();

                for (i, text) in ["B", "I", "H2", "❞", "\u{e73a}", "</>"].iter().enumerate() {
                    let x = px(4) + i as i32 * step(w);
                    let over = hot == Some(i as i32);
                    if over {
                        round(
                            dc,
                            RECT {
                                left: x + px(1),
                                right: x + step(w) - px(1),
                                top: y + px(4),
                                bottom: r.bottom - px(4),
                            },
                            mix(
                                bg,
                                control,
                                if pressed == hot {
                                    76
                                } else if dark(bg) {
                                    46
                                } else {
                                    30
                                },
                            ),
                            px(8),
                        );
                    }
                    label.bold = i != 3;
                    label.italic = i == 1;
                    let tools = if i == 4 {
                        glyph(15)
                    } else {
                        typeface(
                            &label,
                            match i {
                                2 => 14,
                                3 => 20,
                                5 => 13,
                                _ => 16,
                            },
                            false,
                            false,
                        )
                    };
                    let previous = SelectObject(dc, tools);
                    draw_text(
                        dc,
                        text,
                        x,
                        y,
                        x + step(w),
                        toolbar(h),
                        if over { control } else { mix(fg, a, 65) },
                        DT_CENTER,
                    );
                    SelectObject(dc, previous);
                    DeleteObject(tools);
                }
                SelectObject(dc, f);
                if let Some(id @ 0..=5) = hot {
                    let x = px(10) + 6 * step(w);
                    let end = w - px(s.pad + 60);
                    let labels = ["加粗", "斜体", "标题", "引用", "待办", "代码"];
                    let keys = ["加粗  Ctrl+B", "斜体  Ctrl+I"];
                    if end - x >= px(30) {
                        let hint = if end - x >= px(86) && id < 2 {
                            keys[id as usize]
                        } else {
                            labels[id as usize]
                        };
                        draw_text(dc, hint, x, y, end, toolbar(h), mix(bg, fg, 205), 0);
                    }
                } else if file {
                    let left = px(12) + 6 * step(w);
                    let right = w - px(s.pad + 66);
                    if right - left >= px(88) {
                        draw_text(
                            dc,
                            if right - left >= px(160) {
                                "Ctrl+S  保存  ·  Esc  退出"
                            } else {
                                "Ctrl+S  保存"
                            },
                            left,
                            y,
                            right,
                            toolbar(h),
                            mix(bg, fg, 185),
                            0,
                        );
                    }
                }
            } else {
                draw_text(
                    dc,
                    if with(h, |v| v.n.todo) {
                        "每行一项"
                    } else if GetWindowTextLengthW(with(h, |v| v.edit)) == 0 && w >= px(240) {
                        "直接输入  ·  F2 改标题"
                    } else if w >= px(300) {
                        "纯文本  ·  Ctrl+Enter 完成"
                    } else {
                        "纯文本"
                    },
                    px(s.pad),
                    y,
                    w - px(70),
                    toolbar(h),
                    mix(bg, fg, 183),
                    0,
                );
            }
            // Keep the full failure message clear of the last tool on narrow notes.
            let inset = if md {
                status_inset(w, s.pad)
            } else {
                px(s.pad)
            };
            let (status, failed) = if file {
                files::status(h)
            } else {
                (
                    if FAILED.get() {
                        "保存失败"
                    } else if PENDING.get() {
                        "保存中"
                    } else {
                        "已保存"
                    },
                    FAILED.get(),
                )
            };
            draw_text(
                dc,
                status,
                w - inset - px(56),
                y,
                w - inset,
                toolbar(h),
                if failed {
                    if dark(bg) {
                        0xff999e
                    } else {
                        0xb72b40
                    }
                } else {
                    mix(bg, fg, 186)
                },
                DT_RIGHT,
            );
        }
        SelectObject(dc, orig);
        DeleteObject(f);
        DeleteObject(head);
    }
}
fn tool_index(x: i32, width: i32) -> Option<i32> {
    let offset = x - px(4);
    if offset < 0 {
        return None;
    }
    let id = offset / step(width);
    (id < 6).then_some(id)
}
pub unsafe fn tool_at(h: HWND, x: i32, y: i32) -> Option<i32> {
    let r = rect(h);
    if x < 0 || y < 0 || x >= r.right || y >= r.bottom {
        return None;
    }
    if y < header(h) && x >= r.right - px(72) {
        return Some(6);
    }
    if (files::editing(h) || with(h, |v| v.n.markdown && v.title_edit.is_null()))
        && y >= r.bottom - toolbar(h)
    {
        return tool_index(x, r.right);
    }
    None
}
pub unsafe fn tool_hover(h: HWND, hit: Option<i32>) {
    let old = with(h, |v| std::mem::replace(&mut v.hot_tool, hit));
    if old == hit {
        return;
    }
    let mut r = rect(h);
    if old != Some(6) && hit != Some(6) {
        r.top = r.bottom - toolbar(h);
    } else if old.is_none() || hit.is_none() {
        r.bottom = header(h);
    }
    InvalidateRect(h, &r, 0);
}
pub unsafe fn editor_click(h: HWND, x: i32, y: i32) {
    let hit = tool_at(h, x, y);
    if let Some(pressed) = with(h, |v| v.pressed_tool.take()) {
        if GetCapture() == h {
            ReleaseCapture();
        }
        tool_hover(h, hit);
        InvalidateRect(h, null(), 0);
        if hit != Some(pressed) {
            return;
        }
    }
    match hit {
        Some(6) => edit(h, false),
        Some(id) => format_selection(h, id),
        None if files::editing(h) => files::click(h, x, y),
        None => {}
    }
}
#[test]
fn toolbar_hits_match_rendered_buttons() {
    for dpi in [96, 120, 144, 168, 192] {
        let _scale = display::enter(dpi);
        for width in [px(220), px(310), px(480)] {
            let d = step(width);
            assert!(width - status_inset(width, 40) - px(56) >= px(4) + 6 * d);
            assert_eq!(tool_index(px(4) - 1, width), None);
            for i in 0..6 {
                assert_eq!(tool_index(px(4) + i * d + d / 2, width), Some(i));
            }
            assert_eq!(tool_index(px(4) + 6 * d, width), None);
        }
    }
}
pub unsafe fn format_selection(h: HWND, id: i32) {
    let e = with(h, |v| v.edit);
    let (mut start, mut end) = (0u32, 0u32);
    SendMessageW(
        e,
        0xb0,
        (&mut start as *mut u32) as usize,
        (&mut end as *mut u32) as isize,
    );
    let buf: Vec<u16> = contents(e).replace("\r\n", "\n").encode_utf16().collect();
    let (mut l, mut r) = (start as usize, end as usize);
    if l > r || r > buf.len() {
        return;
    }
    let (replacement, from, to) = if matches!(id, 2..=4) {
        let prefix = ["## ", "> ", "- [ ] "][(id - 2) as usize];
        l = buf[..l].iter().rposition(|x| *x == 10).map_or(0, |i| i + 1);
        if r > l && buf[r - 1] == 10 {
            r -= 1;
            if r > l && buf[r - 1] == 13 {
                r -= 1;
            }
        }
        r += buf[r..]
            .iter()
            .position(|x| *x == 13 || *x == 10)
            .unwrap_or(buf.len() - r);
        let old = String::from_utf16_lossy(&buf[l..r]);
        let remove = old.split("\n").all(|s| s.starts_with(prefix));
        let value = old
            .split("\n")
            .map(|s| {
                if remove {
                    s[prefix.len()..].to_string()
                } else {
                    format!("{prefix}{s}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let to = l + value.encode_utf16().count();
        (value, if start == end { to } else { l }, to)
    } else {
        let mark = match id {
            0 => "**",
            1 => "*",
            _ => "\x60",
        };
        let n = mark.len();
        let m: Vec<_> = mark.encode_utf16().collect();
        let old = String::from_utf16_lossy(&buf[l..r]);
        if l >= n && buf[l - n..l] == m && buf.get(r..r + n) == Some(m.as_slice()) {
            l -= n;
            r += n;
            (old, l, r - 2 * n)
        } else {
            (format!("{mark}{old}{mark}"), l + n, r + n)
        }
    };
    SetFocus(e);
    SendMessageW(e, 0xb1, l, r as isize);
    SendMessageW(e, 0xc2, 1, wide(&replacement).as_ptr() as isize);
    SendMessageW(e, 0xb1, from, to as isize);
}

pub(crate) unsafe fn sync_colors(h: HWND, e: HWND) {
    let (bg, fg, _) = colors(h);
    SendMessageW(e, WM_USER + 67, 0, rgb(bg) as isize);
    let mut cf = [0u32; 29];
    cf[0] = 116;
    cf[1] = 0x40000000;
    cf[5] = rgb(fg);
    SendMessageW(e, WM_USER + 68, 4, cf.as_ptr() as isize);
}

// Draw the reading row first in physical pixels. Converting logical units
// straight to twips lets RichEdit round up where the reader rounds down.
fn row_twips(logical: i32) -> u32 {
    let dpi = DPI.get();
    ((px(logical) * 1440 + dpi / 2) / dpi) as u32
}

#[test]
fn editor_pitch_matches_individually_rounded_reading_rows() {
    for dpi in [96, 120, 144, 168, 192] {
        let _scope = display::enter(dpi);
        let rendered = |n| (row_twips(n) as i32 * dpi + 720) / 1440;
        for (height, paragraph) in [(27, 0), (28, 2), (30, 0), (31, 3)] {
            assert_eq!(
                rendered(height) + rendered(paragraph),
                px(height) + px(paragraph)
            );
        }
    }
}

// RichEdit 4.1, paragraph layout with plain text storage. PARAFORMAT2 is 188 bytes on Windows.
pub unsafe fn sync_editor(h: HWND) {
    let e = with(h, |v| v.edit);
    let s = style(h);
    sync_colors(h, e);
    let mut pf = [0u32; 47];
    pf[0] = 188;
    pf[1] = 0x100 | 0x80;
    pf[40] = row_twips(s.paragraph);
    pf[41] = row_twips((s.size + s.gap).max(s.size * 3 / 2));
    if !files::editing(h) && with(h, |v| v.n.todo && v.n.active == 0) {
        // A checklist has its own two-pixel row allowance and no paragraph gap.
        pf[40] = 0;
        pf[41] = row_twips((s.size + s.gap + 2).max(s.size * 3 / 2));
    }
    pf[42] = 4 << 16;
    // Match the DrawText row pitch for the same face, without clipping fallback fonts.
    if with(h, |v| {
        v.reader.original.is_none()
            && !v.n.markdown
            && !v.n.todo
            && v.n.active == 0
            && !v.n.smooth_edit
    }) && s.kind != 5
        && s.gap == 10
        && s.paragraph == 0
    {
        let dc = GetDC(e);
        if !dc.is_null() {
            let old = SelectObject(dc, with(h, |v| v.font));
            let mut extent = SIZE::default();
            if GetTextExtentPoint32W(dc, wide("中").as_ptr(), 1, &mut extent) != 0 && extent.cy > 0
            {
                let dpi = DPI.get();
                pf[41] = ((extent.cy * 1440 + dpi / 2) / dpi) as u32;
            }
            SelectObject(dc, old);
            ReleaseDC(e, dc);
        }
    }
    SendMessageW(e, 0xb1, 0, -1);
    SendMessageW(e, WM_USER + 71, 0, pf.as_ptr() as isize);
    SendMessageW(e, 0xb1, 0, 0);
    SendMessageW(e, 0xd3, 3, 0);
}
