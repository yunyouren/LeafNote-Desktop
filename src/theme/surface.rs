//! Pixel-centred window coverage. All inputs and outputs use premultiplied BGRA.
use super::*;

pub(super) struct Gradient {
    dx: f32,
    dy: f32,
    origin: f32,
}
impl Gradient {
    pub fn new(w: i32, h: i32, degrees: u16) -> Self {
        let (dy, dx) = (degrees as f32).to_radians().sin_cos();
        let a = (w - 1) as f32 * dx;
        let b = (h - 1) as f32 * dy;
        let scale = 255.0 / (a.abs() + b.abs()).max(0.0001);
        Self {
            dx: dx * scale,
            dy: dy * scale,
            origin: -(a.min(0.) + b.min(0.)) * scale,
        }
    }
    pub fn at(&self, x: i32, y: i32) -> u32 {
        (self.origin + x as f32 * self.dx + y as f32 * self.dy)
            .round()
            .clamp(0., 255.) as u32
    }
}

fn blend(a: u32, b: u32, t: f32) -> u32 {
    let q = (255. * t.clamp(0., 1.) + 0.5) as u32;
    let alpha = ((a >> 24) * (255 - q) + (b >> 24) * q) / 255;
    (alpha << 24) | mix(a, b, q)
}

// Integrate only pixels intersected by the arc. Fold both axes onto the
// same octant so transposed corners agree even at small radii.
fn coverage(u: f32, v: f32, radius: f32, distance: f32) -> f32 {
    if distance.abs() >= 0.71 || radius <= 0. || u >= radius || v >= radius {
        return (distance + 0.5).clamp(0., 1.);
    }
    if radius == 1. && u == 0.5 && v == 0.5 {
        return std::f32::consts::FRAC_PI_4;
    }
    let x = radius - u.max(v);
    let y = radius - u.min(v);
    // Integrate the full strip exactly, then use two Gauss samples only
    // between the crossings. Uniform samples can miss a thin sliver.
    let extent = |z: f32| (radius * radius - z * z).max(0.).sqrt();
    let left = x - 0.5;
    let right = x + 0.5;
    let start = extent(y + 0.5).clamp(left, right);
    let end = extent(y - 0.5).clamp(start, right);
    let half = (end - start) * 0.5;
    let mid = start + half;
    let offset = half * 0.577_350_26;
    let sum = extent(mid - offset) + extent(mid + offset) - 2. * (y - 0.5);
    (start - left + half * sum).clamp(0., 1.)
}

// The centre of an even-width glyph sits between two physical pixels.
pub(super) fn shape_alpha(x: i32, y: i32, half: i32, radius: i32) -> f32 {
    if half <= 0 {
        return 0.;
    }
    let u = (half - x.max(-x - 1)) as f32 - 0.5;
    let v = (half - y.max(-y - 1)) as f32 - 0.5;
    let r = radius.clamp(0, half) as f32;
    if u >= r || v >= r {
        return (u.min(v) + 0.5).clamp(0., 1.);
    }
    coverage(u, v, r, r - ((r - u).powi(2) + (r - v).powi(2)).sqrt())
}

// Area of a unit pixel cut by a straight edge with unit normal (nx, ny).
// The projection of a square has a flat centre and triangular tails.
fn cut_coverage(d: f32, ny: f32) -> f32 {
    if d.abs() >= 0.71 {
        return if d > 0. { 1. } else { 0. };
    }
    let nx = (1. - ny * ny).max(0.).sqrt();
    let (a, b) = (nx.max(ny), nx.min(ny));
    if d.abs() <= (a - b) * 0.5 || b == 0. {
        return (0.5 + d / a).clamp(0., 1.);
    }
    let tail = ((a + b) * 0.5 - d.abs()).max(0.).powi(2) / (2. * a * b);
    if d < 0. {
        tail
    } else {
        1. - tail
    }
}

// Coverage for filled regions uses the same pixel centres as the window corners.
pub(super) fn region_alpha(x: i32, y: i32, w: i32, h: i32, radius: i32, card: bool) -> u32 {
    let u = x.min(w - 1 - x) as f32 + 0.5;
    let v = y.min(h - 1 - y) as f32 + 0.5;
    let r = radius as f32;
    let d = if u < r && v < r {
        r - ((r - u).powi(2) + (r - v).powi(2)).sqrt()
    } else {
        u.min(v)
    };
    let outer = coverage(u, v, r, d);
    let rim = if card && d < 1.71 {
        outer - coverage(u - 1., v - 1., r - 1., d - 1.)
    } else {
        0.
    };
    (90. * outer + 50. * rim + 0.5) as u32
}

// Ambient light around the whole sheet plus a shorter contact shadow below.
// Both terms vanish at the window boundary, including at fractional DPI.
fn shadow(distance: f32, inset: i32, down: f32, depth: u8) -> u32 {
    if inset == 0 || distance <= -(inset as f32) + 0.5 {
        return 0;
    }
    let t = (1. + distance.min(0.) / (inset as f32 - 0.5)).clamp(0., 1.);
    let ambient = t * t * (3. - 2. * t);
    // Keep the contact lobe close to the sheet and soften the midtones.
    let contact = (t * t) * (t * t);
    let strength = if depth == 1 { 0.68 } else { 1. };
    let a = ((ambient * (28. + 12. * down) + contact * (14. + 12. * down)) * strength + 0.5) as u32;
    (a << 24) | mix(0, 0x17212d, a)
}

// Sample the irregular outline once per column or row. Its offset is measured
// from the paper, not the bitmap edge, so depth never swallows a cut-out.
fn profile(length: i32, periods: i32, band: i32) -> Vec<f32> {
    let scale = band as f32 / 10.;
    (0..length)
        .map(|i| {
            let x = i as f32 + 0.5;
            if periods == 0 {
                let noise = ((i as u32).wrapping_mul(2654435761) >> 30) as f32;
                let t = x / scale;
                ((t * 0.15).sin() * 1.6 + (t * 0.043).sin() * 2. + 4.) * scale + noise * 0.7
            } else {
                let phase = std::f32::consts::TAU * x * periods as f32 / length as f32;
                (1. + phase.cos()) * band as f32 * 0.48
            }
        })
        .collect()
}

// Visit only the perimeter. Applying this after tinting keeps title and cell
// backgrounds from filling the translucent fringe of a corner.
pub(super) fn finish(p: &mut [u32], w: i32, h: i32, s: &Style) {
    let inset = px(3 * s.depth as i32).min(w.min(h) / 4);
    let radius = px(s.radius).min(w.min(h) / 2 - inset);
    let edge = px(s.edge as i32);
    let band = px(10).max(1);
    let fold = px(30).min(w.min(h) / 4);
    let horizontal = match s.shape {
        1 => profile(w, 0, band),
        3 => profile(w, 5, band),
        _ => Vec::new(),
    };
    let vertical = if s.shape == 3 {
        profile(h, 4, band)
    } else {
        Vec::new()
    };
    let strip = inset + edge + 1 + if s.shape == 3 { band } else { 0 };
    let corner = strip + radius;
    let glass = s.kind == 2;
    let alpha = (s.opacity as u32 * 255 / 100).max(1);
    let border = (alpha.max(212) << 24) | mix(0, s.line, alpha.max(212));
    for (y, row) in p.chunks_exact_mut(w as usize).enumerate() {
        let y = y as i32;
        let dy = y.min(h - 1 - y);
        let span = if dy < strip || (s.shape == 1 && h - 1 - y < strip + band + 2) {
            w
        } else if dy < corner {
            corner.min(w)
        } else {
            strip.min(w)
        };
        let span = if s.shape == 2 && h - 1 - y < inset + fold {
            span.max((inset + fold).min(w))
        } else {
            span
        };
        let light = 1. - y as f32 / h as f32;
        for x in (0..span).chain((w - span).max(span)..w) {
            let dx = x.min(w - 1 - x);
            let u = (dx - inset) as f32 + 0.5;
            let v = (dy - inset) as f32 + 0.5;
            let r = radius as f32;
            let (distance, normal_y) = if u < r && v < r {
                let len = ((r - u).powi(2) + (r - v).powi(2)).sqrt();
                (r - len, (r - v) / len)
            } else {
                (u.min(v), if v <= u { 1. } else { 0. })
            };
            let value = &mut row[x as usize];
            let (cut, cut_normal) = match s.shape {
                1 if y >= h / 2 => (v - horizontal[x as usize], 1.),
                2 if x >= w - inset - fold && y >= h - inset - fold => {
                    // The crease is darkest at the cut and picks up the theme's line colour.
                    let d = u + v - fold as f32;
                    let t = (d / fold.max(1) as f32).clamp(0., 1.);
                    *value = composite(*value, s.line, (98. - 68. * t) as u32);
                    (
                        d * std::f32::consts::FRAC_1_SQRT_2,
                        std::f32::consts::FRAC_1_SQRT_2,
                    )
                }
                3 => {
                    let a = v - horizontal[x as usize];
                    let b = u - vertical[y as usize];
                    if a <= b {
                        (a, 1.)
                    } else {
                        (b, 0.)
                    }
                }
                _ => (f32::INFINITY, 0.),
            };
            let clipped = cut < distance;
            let distance = distance.min(cut);
            if distance >= edge as f32 + 1.5 {
                continue;
            }
            let outer = if clipped {
                cut_coverage(distance, cut_normal)
            } else {
                coverage(u, v, r, distance)
            };
            let shade = if outer < 1. && inset > 0 {
                let normal_y = if clipped { cut_normal } else { normal_y };
                let down = if y < h / 2 { -normal_y } else { normal_y };
                shadow(distance, inset, down, s.depth)
            } else {
                0
            };
            if outer == 0. {
                *value = shade;
                continue;
            }
            let mut face = *value;
            if edge > 0 && (s.shape == 0 || face >> 24 > 0) {
                let e = edge as f32;
                let inner = if clipped {
                    cut_coverage(distance - e, cut_normal)
                } else {
                    coverage(
                        u - e,
                        v - e,
                        r - e,
                        if r > e { distance - e } else { u.min(v) - e },
                    )
                };
                let fraction = 1. - inner / outer;
                face = blend(
                    face,
                    border,
                    fraction * if glass { 0.42 + light * 0.56 } else { 1. },
                );
            }
            *value = blend(shade, face, outer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyphs_integrate_the_disc_and_edges_without_a_half_pixel_bias() {
        for r in [3, 5, 7, 8, 12, 16] {
            let mut area = 0.;
            for x in -r..r {
                for y in -r..r {
                    let a = shape_alpha(x, y, r, r);
                    assert_eq!(a, shape_alpha(-1 - y, x, r, r));
                    assert_eq!(shape_alpha(x, y, r, 0), 1.);
                    area += a;
                }
            }
            assert!((area - std::f32::consts::PI * (r * r) as f32).abs() < 0.2);
        }
        let q = std::f32::consts::FRAC_1_SQRT_2;
        for i in 0..=16 {
            let t = i as f32 / 16.;
            let a = cut_coverage(-t * q, q);
            assert!((a - (1. - t).powi(2) * 0.5).abs() < 0.0001);
            assert!((a + cut_coverage(t * q, q) - 1.).abs() < 0.0001);
        }
    }

    #[test]
    fn card_rim_is_symmetric_and_not_clipped() {
        for radius in [1, 4, 9, 18] {
            assert_eq!(region_alpha(30, 0, 61, 41, radius, true), 140);
            assert_eq!(region_alpha(30, 20, 61, 41, radius, true), 90);
            for y in 0..20 {
                for x in 0..30 {
                    let a = region_alpha(x, y, 61, 41, radius, true);
                    assert!(a <= 140);
                    assert_eq!(a, region_alpha(60 - x, 40 - y, 61, 41, radius, true));
                }
            }
        }
    }
    #[test]
    fn arc_matches_area_and_symmetry() {
        for r in [4, 7, 15, 22, 44] {
            let mut area = 0.;
            for x in 0..r {
                for y in 0..r {
                    let (u, v, r) = (x as f32 + 0.5, y as f32 + 0.5, r as f32);
                    let d = r - ((r - u).powi(2) + (r - v).powi(2)).sqrt();
                    let a = coverage(u, v, r, d);
                    assert_eq!(a, coverage(v, u, r, d));
                    area += a;
                }
            }
            assert!((area - std::f32::consts::FRAC_PI_4 * (r * r) as f32).abs() < 0.12);
        }
    }
    #[test]
    fn corner_coverage_matches_dense_reference() {
        for radius in [1, 2, 3, 7, 12, 15, 24, 44, 88] {
            let r = radius as f32;
            for x in 0..radius {
                for y in 0..=x {
                    let u = x as f32 + 0.5;
                    let v = y as f32 + 0.5;
                    let distance = r - ((r - u).powi(2) + (r - v).powi(2)).sqrt();
                    if distance.abs() > 0.71 {
                        continue;
                    }
                    let expected = (0..1024)
                        .map(|i| {
                            let z = r - x as f32 - (i as f32 + 0.5) / 1024.;
                            ((r * r - z * z).sqrt() - r + y as f32 + 1.).clamp(0., 1.)
                        })
                        .sum::<f32>()
                        / 1024.;
                    let delta = (coverage(u, v, r, distance) - expected).abs();
                    assert!(delta * 255. < 1., "{radius} {x} {y} {delta}");
                }
            }
        }
    }
    #[test]
    fn cutouts_preserve_a_clear_margin_and_attach_shadows_to_paper() {
        for dpi in [96, 120, 144, 168, 192] {
            let _scale = display::enter(dpi);
            let (w, h) = (px(200), px(140));
            let mut s = Style::paper();
            s.radius = 10;
            s.edge = 1;
            s.depth = 2;
            for shape in 1..=3 {
                s.shape = shape;
                let mut p = vec![0xffffffff; (w * h) as usize];
                finish(&mut p, w, h, &s);
                let pixel = |x: i32, y: i32| p[(y * w + x) as usize];
                assert_eq!(pixel(w / 2, h / 2), 0xffffffff);
                for x in 0..w {
                    assert_eq!(pixel(x, h - 1), 0);
                    assert_eq!(pixel(x, 0), 0);
                }
                // No isolated rectangular fringe after the paper has ended.
                // Keep the scan away from the wavy side wall.
                let margin = px(if shape == 3 { 22 } else { 8 });
                for x in px(30)..w - margin {
                    let mut previous = 255;
                    for y in h - px(44)..h {
                        let a = pixel(x, y) >> 24;
                        assert!(a <= previous, "{dpi} {shape} {x} {y} {a} {previous}");
                        previous = a;
                    }
                }
                if shape == 2 {
                    let center = w - px(6) - px(30) / 2 - 1;
                    let y = h - px(6) - px(30) + px(30) / 2;
                    let a = pixel(center, y) >> 24;
                    assert!((120..=170).contains(&a));
                    assert_eq!(pixel(center, h - px(3)), 0);
                }
            }
        }
    }
    #[test]
    fn shadow_is_monotone_and_has_no_cutoff() {
        for inset in [3, 6, 7, 9, 12] {
            for down in [-1., 0., 1.] {
                let mut previous = 0;
                for x in 0..inset {
                    let a = shadow((x - inset) as f32 + 0.5, inset, down, 2) >> 24;
                    if x == 0 {
                        assert_eq!(a, 0);
                    }
                    assert!(a >= previous && a < 84);
                    previous = a;
                }
            }
        }
    }
    #[test]
    fn gradient_uses_the_full_circle() {
        let g = Gradient::new(301, 201, 210);
        assert_eq!((g.at(0, 0), g.at(300, 200)), (255, 0));
        assert_ne!(g.at(300, 0), Gradient::new(301, 201, 225).at(300, 0));
        assert_eq!(Gradient::new(301, 201, 270).at(150, 0), 255);
    }
    #[test]
    fn translucent_white_has_no_dark_fringe() {
        let mut s = Style::paper();
        s.radius = 12;
        let mut p = vec![0x99999999; 80 * 60];
        finish(&mut p, 80, 60, &s);
        assert!(p.iter().any(|&v| v > 0 && v < 0x99999999));
        for c in p {
            assert_eq!(c, (c >> 24) * 0x1010101)
        }
    }
    #[test]
    fn shadow_fades_out_and_is_stronger_below() {
        let mut s = Style::paper();
        s.depth = 2;
        let mut p = vec![0xffffffff; 80 * 60];
        finish(&mut p, 80, 60, &s);
        assert_eq!(p[0], 0);
        assert!(p[80 * 57 + 40] > p[80 * 2 + 40]);
        assert_eq!(p[80 * 30 + 40], 0xffffffff);
    }
}
