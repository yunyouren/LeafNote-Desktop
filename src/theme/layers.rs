use super::*;

// Logical dimensions are shared by the live note, the Studio bitmap and click handling.
pub(super) fn extra(s: &Style, ht: i32) -> i32 {
    let wanted = match s.layout {
        2 | 3 => px(s.cover_height),
        4 => px(54),
        _ => 0,
    };
    wanted.min((ht - px(s.bar + s.size + s.gap + 54)).max(0))
}
fn asset(name: &str) -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.parent()
                .map(|d| d.join("assets").join(name).to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

// Decode into a bounded, straight-alpha surface so transparent stickers also work on glass.
pub(super) unsafe fn raster(
    name: &str,
    w: i32,
    h: i32,
    crop: bool,
    angle: i32,
    shrink_only: bool,
) -> Option<(Vec<u32>, i32, i32)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let img = picture(name)?;
    let (mut iw, mut ih) = (0, 0);
    gp::GdipGetImageWidth(img, &mut iw);
    gp::GdipGetImageHeight(img, &mut ih);
    let mut result = None;
    if iw > 0 && ih > 0 && iw as u64 * ih as u64 <= 64000000 {
        let scale = (w as f64 / iw as f64).min(h as f64 / ih as f64);
        let scale = if shrink_only { scale.min(1.) } else { scale };
        let (dw, dh) = if crop {
            (w, h)
        } else {
            (
                ((iw as f64 * scale).round() as i32).max(1),
                ((ih as f64 * scale).round() as i32).max(1),
            )
        };
        let (sin, cos) = (angle as f32).to_radians().sin_cos();
        let rw = dw as f32 * cos.abs() + dh as f32 * sin.abs();
        let rh = dh as f32 * cos.abs() + dw as f32 * sin.abs();
        let fit = (w as f32 / rw).min(h as f32 / rh).min(1.);
        let tw = ((rw * fit).round() as i32).clamp(1, w);
        let th = ((rh * fit).round() as i32).clamp(1, h);
        let mut pixels = vec![0u32; (tw * th) as usize];
        let mut bm = nil();
        let mut g = nil();
        const ARGB32: i32 = 0x26200a;
        if gp::GdipCreateBitmapFromScan0(
            tw,
            th,
            tw * 4,
            ARGB32,
            pixels.as_mut_ptr().cast(),
            &mut bm,
        ) == 0
        {
            if gp::GdipGetImageGraphicsContext(bm.cast(), &mut g) == 0 {
                gp::GdipSetInterpolationMode(g, gp::InterpolationModeHighQualityBicubic);
                gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
                let k = (tw as f64 / iw as f64).max(th as f64 / ih as f64);
                let sw = if crop {
                    ((tw as f64 / k).round() as i32).max(1)
                } else {
                    iw as i32
                };
                let sh = if crop {
                    ((th as f64 / k).round() as i32).max(1)
                } else {
                    ih as i32
                };
                if angle != 0 {
                    gp::GdipTranslateWorldTransform(
                        g,
                        tw as f32 / 2.,
                        th as f32 / 2.,
                        gp::MatrixOrderPrepend,
                    );
                    gp::GdipRotateWorldTransform(g, angle as f32, gp::MatrixOrderPrepend);
                    gp::GdipScaleWorldTransform(g, fit, fit, gp::MatrixOrderPrepend);
                    gp::GdipTranslateWorldTransform(
                        g,
                        -(dw as f32) / 2.,
                        -(dh as f32) / 2.,
                        gp::MatrixOrderPrepend,
                    );
                }
                let ok = gp::GdipDrawImageRectRectI(
                    g,
                    img,
                    0,
                    0,
                    dw,
                    dh,
                    (iw as i32 - sw) / 2,
                    (ih as i32 - sh) / 2,
                    sw,
                    sh,
                    gp::UnitPixel,
                    null(),
                    0,
                    nil(),
                ) == 0;
                gp::GdipDeleteGraphics(g);
                if ok {
                    result = Some((pixels, tw, th));
                }
            }
            gp::GdipDisposeImage(bm.cast());
        }
    }
    gp::GdipDisposeImage(img);
    result
}
fn put(p: &mut [u32], w: i32, x: i32, y: i32, c: u32, a: u32) {
    if x >= 0 && x < w && y >= 0 {
        if let Some(v) = p.get_mut((y * w + x) as usize) {
            *v = composite(*v, c, a.min(255));
        }
    }
}
pub(super) fn stripe(s: &Style, height: i32) -> Option<(RECT, u32)> {
    (s.layout == 1).then(|| {
        (
            RECT {
                left: px(6),
                top: px(14),
                right: px(10),
                bottom: height - px(14),
            },
            tint(s.accent, s.ink),
        )
    })
}

pub(super) unsafe fn decorate(
    bounds: &mut Option<Sticker>,
    s: &Style,
    p: &mut [u32],
    w: i32,
    h: i32,
) -> bool {
    let mut ok = true;
    let bar = px(s.bar);
    let extra = extra(s, h);
    if let Some((stripe, color)) = stripe(s, h) {
        for y in stripe.top..stripe.bottom {
            for x in stripe.left..stripe.right {
                put(p, w, x, y, color, 238)
            }
        }
    }
    if matches!(s.layout, 2 | 3) && extra > 0 {
        let m = if s.layout == 3 {
            px(12)
        } else {
            px(3 * s.depth as i32 + 1)
        };
        let path = if s.cover.is_empty() {
            asset(if s.layout == 3 {
                "photo.jpg"
            } else {
                "sea.jpg"
            })
        } else {
            s.cover.clone()
        };
        if let Some((data, tw, th)) = raster(&path, w - 2 * m, extra, true, 0, false) {
            for y in 0..th {
                for x in 0..tw {
                    let c = data[(y * tw + x) as usize];
                    put(p, w, m + x, bar + y, c, c >> 24);
                }
            }
        } else {
            ok = false;
        }
    }

    if h <= bar {
        return ok;
    }
    if s.fastener == 1 {
        let a = px(40).min(w / 4);
        for x in -a..a {
            for y in 0..px(14) {
                let n = (x * 137 + y * 727).unsigned_abs() % 31;
                if x.abs() + ((y * 11) % 4) < a {
                    put(
                        p,
                        w,
                        w / 2 + x,
                        y + px(2 + 3 * s.depth as i32) + (a - x) / 30,
                        0xb1b97d,
                        170 + n,
                    );
                }
            }
        }
    } else if s.fastener == 2 {
        let r = px(9).max(1);
        for y in -r..=r {
            for x in -r..=r {
                let d = ((x * x + y * y) as f32).sqrt();
                let color = mix(
                    0xff886a,
                    0xa62622,
                    (((x + y + 2 * r) * 255) / (4 * r)) as u32,
                );
                put(
                    p,
                    w,
                    w / 2 + x,
                    r + 1 + y,
                    color,
                    ((r as f32 + 0.5 - d).clamp(0., 1.) * 255.) as u32,
                );
            }
        }
    }
    if s.sticker != 0 {
        let path = match s.sticker {
            1 => asset("fern.png"),
            2 => asset("kitten.png"),
            _ => s.sticker_file.clone(),
        };
        let side = px(s.sticker_size).min(w).min(h);
        if let Some((data, tw, th)) = raster(&path, side, side, false, s.sticker_angle, false) {
            let x0 = (w - tw) * s.sticker_x / 100;
            let y0 = (h - th) * s.sticker_y / 100;
            let mut under = Vec::with_capacity(data.len());
            for row in y0..y0 + th {
                let i = (row * w + x0) as usize;
                under.extend_from_slice(&p[i..i + tw as usize]);
            }
            *bounds = Some(Sticker {
                rect: (x0, y0, tw, th),
                under,
            });
            for y in 0..th {
                for x in 0..tw {
                    let c = data[(y * tw + x) as usize];
                    put(
                        p,
                        w,
                        x0 + x,
                        y0 + y,
                        c,
                        (c >> 24) * s.sticker_alpha as u32 / 100,
                    );
                }
            }
        } else {
            ok = false
        }
    }
    ok
}
pub(super) unsafe fn date(
    dc: HDC,
    s: &Style,
    left: i32,
    w: i32,
    height: i32,
    regions: &mut Vec<Region>,
) {
    if s.layout != 4 || height < px(30) {
        return;
    }
    let mut t: SYSTEMTIME = zeroed();
    windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
    let y = px(s.bar);
    let f = typeface(s, 30, true, false);
    let prev = SelectObject(dc, f);
    let flags = DT_SINGLELINE | DT_VCENTER;
    label(
        dc,
        &format!("{:02}", t.wDay),
        left,
        y,
        left + px(56),
        height,
        flags,
    );
    SelectObject(dc, prev);
    DeleteObject(f);
    label(
        dc,
        &format!(
            "{} 月  ·  星期{}",
            t.wMonth,
            ["日", "一", "二", "三", "四", "五", "六"][t.wDayOfWeek as usize]
        ),
        left + px(58),
        y,
        w - left,
        height,
        flags,
    );
    regions.push(Region::new(left, y, w - 2 * left, height, s.accent, AUTO));
}
// Reduce sticker opacity only where the text mask overlaps it. The cached background stays immutable.
pub(super) struct Sticker {
    pub rect: (i32, i32, i32, i32),
    pub under: Vec<u32>,
}
impl Sticker {
    pub fn protect(&self, bg: &mut [u32], mask: &[u32], width: usize) {
        let (x, y, w, h) = self.rect;
        let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
        let r = px(5).max(2) as usize;
        let mut ends = Vec::with_capacity(h);
        for j in 0..h {
            let start = (j + y) * width + x;
            let row = &mask[start..start + w];
            ends.push(
                row.iter()
                    .rposition(|v| v & 255 > 12)
                    .map(|i| i + r + 1)
                    .unwrap_or(0),
            );
        }
        for j in 0..h {
            let end = *ends[j.saturating_sub(r)..(j + r + 1).min(h)]
                .iter()
                .max()
                .unwrap_or(&0);
            for i in 0..end.min(w) {
                let k = (j + y) * width + x + i;
                let original = self.under[j * w + i];
                let a = ((end - i) * 200 / r).min(200) as u32;
                let alpha = ((bg[k] >> 24) * (255 - a) + (original >> 24) * a) / 255;
                bg[k] = (alpha << 24) | mix(bg[k], original, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_fits_at_each_window_scale() {
        for dpi in [96, 120, 144, 168, 192] {
            let _scale = display::enter(dpi);
            let mut s = Style::paper();
            s.cover_height = 64;
            for layout in [2, 3, 4] {
                s.layout = layout;
                for ht in [px(120), px(180), px(220), px(360)] {
                    let band = extra(&s, ht);
                    let top = px(s.bar + 8) + band;
                    assert!(top + px(s.size + 4) <= ht);
                    if ht >= px(220) {
                        assert_eq!(band, px(if layout == 4 { 54 } else { 64 }));
                    }
                }
            }
        }
    }
    #[test]
    fn cover_shrinks_before_body() {
        let mut s = Style::paper();
        let minimum = px(s.bar + s.size + s.gap + 54);
        for layout in [2, 3, 4] {
            s.layout = layout;
            assert_eq!(extra(&s, minimum - 1), 0);
            assert_eq!(extra(&s, minimum + 13), 13);
            let full = if layout == 4 { 54 } else { s.cover_height };
            assert_eq!(extra(&s, minimum + 300), px(full));
        }
    }

    #[test]
    fn sticker_softens_at_text_only() {
        let sticker = Sticker {
            rect: (2, 1, 16, 1),
            under: vec![0xffffffff; 16],
        };
        let mut mask = [0; 40];
        mask[23] = 255;
        let mut bg = [0xff000000; 40];
        sticker.protect(&mut bg, &mask, 20);
        assert!(bg[23] & 255 >= 190);
        assert_eq!(bg[21], 0xff000000);
        assert_eq!(bg[37], 0xff000000);
    }
}
