//! Native input needs a real HWND for the caret, IME and accessibility.
//! Clip it to fully covered pixels. A mouse-transparent owned window draws
//! only the remaining perimeter using the same alpha mask as reading mode.
use super::*;

// The entire pixel must fit inside the inner arc, including its far corner.
fn span(y: i32, w: i32, h: i32, inset: i32, radius: i32) -> (i32, i32) {
    let y = y.min(h - 1 - y) - inset;
    if y < 0 {
        return (0, 0);
    }
    let side = if y >= radius {
        inset
    } else {
        inset + radius - ((y * (2 * radius - y)) as f32).sqrt() as i32
    };
    (side, w - side)
}

// A normal sheet has a single continuous editable area on each scanline.
// Keep cutouts out of the typing area even for a folded or torn-paper theme.
fn outline(p: &mut [u32], w: i32, h: i32, s: &Style, bg: u32) -> Vec<RECT> {
    let depth = px(3 * s.depth as i32).min(w.min(h) / 4);
    let edge = px(s.edge as i32);
    let radius = (px(s.radius).min(w.min(h) / 2 - depth) - edge).max(0);
    let top = if s.bar_bg < AUTO {
        mix(bg, s.bar_bg, 180)
    } else {
        bg
    };
    let mut bands: Vec<RECT> = vec![];
    for (y, row) in p.chunks_exact_mut(w as usize).enumerate() {
        let y = y as i32;
        let (l, r) = span(y, w, h, depth + edge, radius);
        let color = 0xff000000 | if y < px(s.bar) { top } else { bg };
        row[..l as usize].fill(color);
        row[l as usize..r as usize].fill(0);
        row[r as usize..].fill(color);
        if r > l {
            if let Some(prev) = bands.last_mut().filter(|b| b.left == l && b.bottom == y) {
                prev.bottom += 1;
            } else {
                bands.push(RECT {
                    left: l,
                    top: y,
                    right: r,
                    bottom: y + 1,
                });
            }
        }
    }
    surface::finish(p, w, h, s);
    bands
}

unsafe fn clip(bands: &[RECT]) -> HRGN {
    let region = CreateRectRgn(0, 0, 0, 0);
    if region.is_null() {
        return nil();
    }
    for band in bands {
        let part = CreateRectRgnIndirect(band);
        let ok = !part.is_null() && CombineRgn(region, region, part, RGN_OR) != 0;
        if !part.is_null() {
            DeleteObject(part);
        }
        if !ok {
            DeleteObject(region);
            return nil();
        }
    }
    region
}

pub(crate) unsafe fn clear(h: HWND) {
    let frame = with(h, |v| std::mem::replace(&mut v.input_frame, nil()));
    if !frame.is_null() {
        DestroyWindow(frame);
        SetWindowRgn(h, nil(), 0);
    }
}

pub(crate) unsafe fn follow(h: HWND) {
    let frame = with(h, |v| v.input_frame);
    if frame.is_null() {
        return;
    }
    let mut r = RECT::default();
    if GetWindowRect(h, &mut r) != 0 {
        SetWindowPos(
            frame,
            nil(),
            r.left,
            r.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

pub(crate) unsafe fn refresh(h: HWND) {
    if !with(h, |v| v.editing && !v.hidden) {
        return;
    }
    if !update(h) {
        clear(h);
        editor::corner_preference(h);
    }
}

unsafe fn update(h: HWND) -> bool {
    let mut s = style(h);
    let r = rect(h);
    let (w, ht) = (r.right, r.bottom);
    if w < px(32)
        || ht < px(28)
        || w as i64 * ht as i64 > 8_400_000
        || (s.depth == 0 && s.radius == 0 && s.edge == 0)
    {
        return false;
    }
    let mut frame = with(h, |v| v.input_frame);
    if frame.is_null() {
        frame = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            h,
            nil(),
            GetModuleHandleW(null()),
            null(),
        );
        if frame.is_null() {
            return false;
        }
        with(h, |v| v.input_frame = frame);
        editor::reading_corners(frame);
        editor::reading_corners(h);
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -ht;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let dc = CreateCompatibleDC(nil());
    if dc.is_null() {
        return false;
    }
    let mut bits = nil();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, nil(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return false;
    }
    let old = SelectObject(dc, bitmap);
    let alpha = editor::input_alpha(&s);
    s.opacity = 100;
    s.shape = 0;
    let p = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * ht) as usize);
    let bands = outline(p, w, ht, &s, editor::colors(h).0);
    let mut pos = POINT::default();
    ClientToScreen(h, &mut pos);
    let ok = UpdateLayeredWindow(
        frame,
        nil(),
        &pos,
        &SIZE { cx: w, cy: ht },
        dc,
        &POINT::default(),
        0,
        &BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: 1,
        },
        ULW_ALPHA,
    ) != 0;
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    if !ok || bands.is_empty() {
        return false;
    }
    let region = clip(&bands);
    if region.is_null() {
        return false;
    }
    if SetWindowRgn(h, region, 1) == 0 {
        DeleteObject(region);
        return false;
    }
    // Windows owns the HRGN after a successful SetWindowRgn.
    ShowWindow(frame, SW_SHOWNOACTIVATE);
    true
}

#[test]
fn input_plus_frame_matches_reading_without_holes_or_overlap() {
    for dpi in [96, 120, 144, 168, 192] {
        let _scope = display::enter(dpi);
        let (w, h) = (px(231), px(131));
        for (radius, depth, edge) in [(0, 2, 1), (3, 1, 4), (12, 0, 0), (22, 1, 2), (40, 2, 0)] {
            let mut s = Style::paper();
            s.radius = radius;
            s.depth = depth;
            s.edge = edge;
            s.line = 0x46556d;
            let face = 0xff000000 | s.bg;
            let mut reading = vec![face; (w * h) as usize];
            let mut input = vec![0; reading.len()];
            surface::finish(&mut reading, w, h, &s);
            for band in outline(&mut input, w, h, &s, s.bg) {
                for y in band.top..band.bottom {
                    for x in band.left..band.right {
                        let v = &mut input[(y * w + x) as usize];
                        assert_eq!(*v, 0, "overlap {dpi} ({x},{y})");
                        *v = face;
                    }
                }
            }
            assert!(input == reading, "{dpi} {radius} {depth} {edge}");
        }
    }
}
