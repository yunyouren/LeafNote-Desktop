use super::*;

// Only scale the transient display copy. Local font overrides are applied afterwards.
pub(in crate::theme) fn adapt(h: HWND, s: &mut Style, w: i32, ht: i32) {
    let available = ht - px(s.bar + 7) - layers::extra(s, ht);
    let base = s.clone();
    with(h, |v| {
        let root = &v.n.page().unwrap().form.root;
        let room = ((w - px(300)) / px(55))
            .min((available - px(150)) / px(35))
            .clamp(0, 5);
        let max = match s.density {
            0 => 0,
            2 => room + 2,
            _ => room,
        };
        for n in (0..=max).rev() {
            s.size = (base.size + n).min(36);
            s.gap = (base.gap + n).min(28);
            let (mw, mh) = minimum(root, s);
            if mw <= w - 2 * px(4 + 3 * s.depth as i32) && mh <= available {
                break;
            }
        }
    });
    if s.density != 0 {
        s.title_size = s
            .title_size
            .max((s.size + 1).min(24))
            .min((s.bar - 8).max(12));
    }
}
type Size = (i32, i32);
const SINGLE: u32 = DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER;
fn area(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
fn minimum(n: &Node, s: &Style) -> Size {
    match n {
        Node::Cell { kind, look, .. } => {
            let size = look
                .as_ref()
                .and_then(|l| l.font.as_ref())
                .map_or(s.size, |f| f.size);
            let line = px((size + s.gap).max(24));
            match kind {
                Kind::Day => (px(204), line + px(4)),
                Kind::Board => (px(164), line + px(52)),
                Kind::Todo => (px(148), line + px(44)),
                _ => (px(90), line + px(40)),
            }
        }
        Node::Split {
            axis,
            first,
            second,
            ..
        } => {
            let (a, b) = minimum(first, s);
            let (c, d) = minimum(second, s);
            if *axis == Axis::X {
                (a + c, b.max(d))
            } else {
                (a.max(c), b + d)
            }
        }
    }
}
#[derive(Default)]
struct Plan {
    cells: Vec<(usize, RECT)>,
    cuts: Vec<(RECT, Hit)>,
}
impl Plan {
    fn place(&mut self, n: &Node, s: &Style, r: RECT, tag: usize, bit: usize) {
        let Node::Split {
            axis,
            ratio,
            first,
            second,
        } = n
        else {
            self.cells.push((self.cells.len(), r));
            return;
        };
        let (a, b) = minimum(first, s);
        let (c, d) = minimum(second, s);
        let mut one = r;
        let mut two = r;
        let (start, len, handle) = if *axis == Axis::X {
            let w = r.right - r.left;
            let pos = r.left + (w * (*ratio as i32) / 100).clamp(a, w - c);
            one.right = pos;
            two.left = pos;
            (r.left, w, area(pos - px(4), r.top, pos + px(4), r.bottom))
        } else {
            let h = r.bottom - r.top;
            let pos = r.top + (h * (*ratio as i32) / 100).clamp(b, h - d);
            one.bottom = pos;
            two.top = pos;
            (r.top, h, area(r.left, pos - px(4), r.right, pos + px(4)))
        };
        self.place(first, s, one, tag, bit * 2);
        self.place(second, s, two, tag + bit, bit * 2);
        self.cuts
            .push((handle, Hit::Divider(*axis, tag + bit, start, len)));
    }
}

pub(in crate::theme) unsafe fn draw(
    h: HWND,
    dc: HDC,
    s: &Style,
    w: i32,
    ht: i32,
    top: i32,
    regions: &mut Vec<Region>,
    boxes: &mut Vec<(i32, i32, bool)>,
    dots: &mut Vec<(i32, i32, u32)>,
    normal: HFONT,
    strike: HFONT,
    live: bool,
) {
    let (p, mut scroll, target) = with(h, |v| {
        (
            v.n.page().unwrap().clone(),
            v.panels.scroll,
            v.panels.target,
        )
    });
    let mut hits = vec![];
    let mut targets = vec![];
    let mut plan = Plan::default();
    let root = &p.form.root;
    let (mw, mh) = minimum(root, s);
    let margin = px(4 + 3 * s.depth as i32);
    let mut r = area(margin, top, w - margin, ht - px(7));
    let accent = tint(s.accent, s.ink);
    let line = mix(s.bg, s.ink, if editor::dark(s.bg) { 119 } else { 108 });
    let heading = if s.density == 0 {
        s.size.clamp(13, 18)
    } else {
        (s.size + 1).clamp(15, 24)
    };
    let title = typeface(s, heading, true, false);
    let small = typeface(s, 13, false, false);
    let mut day: SYSTEMTIME = zeroed();
    windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut day);
    let compact = r.right - r.left < mw || r.bottom - r.top < mh;
    if compact {
        let i = p.selected;
        let count = p.texts.len();
        let slots = ((w / px(90)).max(1) as usize).min(count);
        let page = if slots < count {
            slots.saturating_sub(1).max(1)
        } else {
            slots
        };
        let start = (i / page) * page;
        let x = if slots < count { px(30) } else { px(5) };
        let width = (w - x * 2) / page as i32;
        let height = px(30);
        SelectObject(dc, small);
        if slots < count {
            for (left, glyph, j) in [
                (0, "‹", (i + count - 1) % count),
                (w - x, "›", (i + 1) % count),
            ] {
                label(dc, glyph, left, r.top, left + x, height, SINGLE | DT_CENTER);
                hits.push((area(left, r.top, left + x, r.top + height), Hit::Tab(j)));
            }
        }
        for j in start..(start + page).min(count) {
            let left = x + width * (j - start) as i32;
            let tab = area(left, r.top, left + width, r.top + height);
            label(
                dc,
                root.cell(j).0,
                left + px(4),
                r.top,
                tab.right - px(4),
                height,
                SINGLE | DT_CENTER,
            );
            if j == i {
                let mut tab_bg = Region::new(
                    left + px(2),
                    r.top + px(1),
                    width - px(4),
                    height - px(2),
                    accent,
                    mix(s.bg, accent, 90),
                );
                tab_bg.radius = px(8);
                regions.push(tab_bg);
            }
            hits.push((tab, Hit::Tab(j)));
        }
        r.top += height;
        plan.cells.push((i, r))
    } else {
        plan.place(root, s, r, 0, 1);
    }
    for (i, cell) in plan.cells {
        let (name, kind, look) = root.cell(i);
        let local = look.map(|l| {
            let mut t = s.clone();
            l.apply(&mut t);
            t
        });
        let s = local.as_ref().unwrap_or(s);
        if let Some(l) = look {
            regions.push(Region::new(
                cell.left,
                cell.top,
                cell.right - cell.left,
                cell.bottom - cell.top,
                s.ink,
                if l.fill.is_some() { s.bg } else { AUTO },
            ));
        }
        let day_row = kind == Kind::Day && !compact;
        let room = (cell.right - cell.left - px(145)).max(0);
        let airy = if compact || s.density == 0 {
            0
        } else {
            (s.density as i32 * 4 + 2).min(room / px(12))
        };
        let inset = px(10 + airy);
        let vertical = if compact { 0 } else { px(6 * s.density as i32) };
        let x = cell.left + inset;
        let right = cell.right - inset;
        let spare = (cell.bottom - cell.top - px(s.size + s.gap + 42)).max(0);
        let pad = if day_row {
            px(2)
        } else {
            px(4) + vertical.min(spare / 4)
        };
        let mut y = cell.top + pad;
        let bottom = cell.bottom - if day_row { px(2) } else { px(4) };
        let title_h = if day_row {
            px((s.size + s.gap).max(24))
        } else {
            px((heading + 7).max(26))
        };
        if day_row && rows(&p.texts[i]).len() <= 1 {
            y = cell.top + ((cell.bottom - cell.top - title_h) / 2).max(px(2));
        }
        let header_y = y;
        let t = &p.texts[i];
        let is_task = matches!(kind, Kind::Todo | Kind::Board | Kind::Day);
        hits.push((cell, Hit::Body(i)));
        if target == Some(i) || kind == Kind::Day && i == (day.wDayOfWeek as usize + 6) % 7 {
            let mut highlight = Region::new(
                cell.left + px(6),
                cell.top + px(2),
                cell.right - cell.left - px(12),
                cell.bottom - cell.top - px(4),
                AUTO,
                mix(s.bg, accent, 85),
            );
            highlight.radius = px(8);
            regions.push(highlight);
        }
        let mut left = x;
        if !compact {
            let end = if day_row {
                x + px(52)
            } else {
                right - if is_task { px(22) } else { 0 }
            };
            SelectObject(dc, title);
            let marked = matches!(kind, Kind::Todo | Kind::Board)
                && end - x >= px(18 + heading * name.chars().count() as i32);
            let mut tx = x;
            if marked {
                let palette = match (kind == Kind::Board, editor::dark(s.bg)) {
                    (true, true) => [0x9db5ee, 0xf0c078, 0x7aced0, 0xd7baff],
                    (true, false) => [0x5377bd, 0xc6832e, 0x308577, 0x8866ae],
                    (false, true) => [0xff9585, 0x8cb5fc, 0xffc979, 0x86d2a2],
                    (false, false) => [0xcf5941, 0x547fc0, 0xca8528, 0x42856c],
                };
                dots.push((x + px(5), y + title_h / 2, palette[i % 4]));
                tx += px(17);
            }
            label(dc, name, tx, y, end, title_h, SINGLE);
            let heading_ink = if marked || day_row && i != (day.wDayOfWeek as usize + 6) % 7 {
                s.ink
            } else if s.kind == 1 || s.kind == 4 || editor::dark(accent) != editor::dark(s.bg) {
                accent
            } else {
                mix(accent, s.ink, 132)
            };
            regions.push(Region::new(x, y, end - x, title_h, heading_ink, AUTO));
            hits.push((area(x, y, end, y + title_h), Hit::Title(i)));
            if day_row {
                left = end + px(6)
            } else {
                y += title_h + px(2) + vertical.min(spare / 5)
            }
        }
        let end = if is_task && (day_row || compact) {
            right - px(24)
        } else {
            right
        };
        if is_task {
            SelectObject(dc, normal);
            let a = header_y;
            label(
                dc,
                "＋",
                right - px(22),
                a,
                right,
                title_h,
                SINGLE | DT_CENTER,
            );
            regions.push(Region::new(
                right - px(22),
                a,
                px(22),
                title_h,
                mix(s.bg, s.ink, 170),
                AUTO,
            ));
            hits.push((area(right - px(22), a, right, a + title_h), Hit::Append(i)));
        }
        if y >= bottom || left >= end {
            continue;
        }
        SelectObject(dc, normal);
        let saved = SaveDC(dc);
        let fonts = look.filter(|l| l.font.is_some()).map(|_| {
            (
                typeface(s, s.size, false, false),
                typeface(s, s.size, false, true),
            )
        });
        let (normal, strike) = fonts.unwrap_or((normal, strike));
        SelectObject(dc, normal);
        IntersectClipRect(dc, left, y, end, bottom);
        if is_task {
            let items = rows(t);
            let board = kind == Kind::Board;
            let height = px((s.size + s.gap).max(24) + if board { 10 + airy } else { 0 });
            if s.kind == 5 && !board && !day_row {
                paper_rules(regions, s, left, end, y, bottom, height)
            }
            let visible = ((bottom - y) / height).max(1) as usize;
            scroll[i] = scroll[i].min(items.len().saturating_sub(visible));
            if items.is_empty() {
                SelectObject(dc, small);
                label(dc, "点击添加…", left, y, end, height, SINGLE);
                regions.push(Region::new(
                    left,
                    y,
                    end - left,
                    height.min(bottom - y),
                    mix(s.bg, s.ink, 155),
                    AUTO,
                ));
            }
            for (idx, raw) in items.into_iter().skip(scroll[i]).take(visible) {
                let cy = y + height / 2;
                let done = checked(raw);
                SelectObject(
                    dc,
                    if done && s.done_strike {
                        strike
                    } else {
                        normal
                    },
                );
                if board {
                    let mut panel = Region::new(
                        left,
                        y,
                        end - left,
                        height - px(4),
                        AUTO,
                        mix(s.bg, s.ink, if editor::dark(s.bg) { 64 } else { 48 }),
                    );
                    panel.radius = px(9);
                    panel.card = true;
                    regions.push(panel);
                    hits.push((area(left, y, end, y + height), Hit::Card(i, idx)));
                    let mut a = left + px(9);
                    let mut b = end - px(9);
                    for prev in [true, false] {
                        let j = if prev {
                            (0..i).rev().find(|j| root.cell(*j).1 == Kind::Board)
                        } else {
                            (i + 1..p.texts.len()).find(|j| root.cell(*j).1 == Kind::Board)
                        };
                        if let Some(j) = j {
                            let xx = if prev {
                                a += px(18);
                                left
                            } else {
                                b -= px(18);
                                end - px(22)
                            };
                            label(
                                dc,
                                if prev { "‹" } else { "›" },
                                xx,
                                y,
                                xx + px(22),
                                height - px(4),
                                SINGLE | DT_CENTER,
                            );
                            regions.push(Region::new(
                                xx,
                                y,
                                px(22),
                                height - px(4),
                                mix(s.bg, s.ink, 185),
                                AUTO,
                            ));
                            hits.push((area(xx, y, xx + px(22), y + height), Hit::Move(i, idx, j)));
                        }
                    }
                    label(dc, raw, a, y, b, height - px(4), SINGLE);
                } else {
                    if cy + px(8) <= bottom {
                        boxes.push((left, cy, done))
                    }
                    hits.push((
                        area(left, y, left + px(23), y + height),
                        Hit::Toggle(i, idx),
                    ));
                    let r = area(left + px(24), y, end, (y + height).min(bottom));
                    hits.push((r, Hit::Text(i, targets.len())));
                    targets.push(input::Target::item(r, t, body(raw)));
                    label(dc, body(raw), left + px(24), y, end, height, SINGLE);
                    if done {
                        regions.push(Region::new(
                            left,
                            y,
                            end - left,
                            height,
                            tint(s.done_ink, mix(s.bg, s.ink, 150)),
                            AUTO,
                        ))
                    }
                }
                y += height;
            }
        } else if t.is_empty() {
            if s.kind == 5 {
                paper_rules(regions, s, left, end, y, bottom, px(s.size + s.gap))
            }
            scroll[i] = 0;
            let height = px(s.size + s.gap).min(bottom - y);
            SelectObject(dc, small);
            label(dc, "点击输入…", left, y, end, height, SINGLE);
            regions.push(Region::new(
                left,
                y,
                end - left,
                height,
                mix(s.bg, s.ink, 160),
                AUTO,
            ));
        } else {
            let mut checks = vec![];
            let first_target = targets.len();
            let before = regions.len();
            let prior = with(h, |v| {
                let old = v.scroll;
                v.scroll = scroll[i];
                old
            });
            markdown::draw(
                h,
                dc,
                s,
                t,
                false,
                left,
                end,
                bottom,
                y,
                scroll[i],
                regions,
                kind == Kind::Markdown,
                &mut checks,
                &mut targets,
                None,
            );
            hits.extend((first_target..targets.len()).map(|j| (targets[j].area, Hit::Text(i, j))));
            for zone in &mut regions[before..] {
                zone.h = zone.h.min(bottom - zone.j).max(0);
                zone.w = zone.w.min(end - zone.i).max(0)
            }
            for (x, cy, yes) in checks {
                if cy + px(8) <= bottom {
                    boxes.push((x, cy, yes))
                }
            }
            with(h, |v| {
                scroll[i] = std::mem::replace(&mut v.scroll, prior);
                for (mut rect, k) in std::mem::take(&mut v.hits) {
                    rect.bottom = rect.bottom.min(bottom);
                    hits.push((rect, Hit::Mark(i, k)))
                }
            })
        }
        RestoreDC(dc, saved);
        if let Some((f, g)) = fonts {
            DeleteObject(f);
            DeleteObject(g);
        }
    }
    for (cut, hit) in plan.cuts {
        let x = cut.left;
        let y = cut.top;
        let a = cut.right - x;
        let b = cut.bottom - y;
        let v = matches!(hit, Hit::Divider(Axis::X, ..));
        // Keep the full drag target while insetting rules from the window edge.
        let gap = px(8);
        regions.push(if v {
            Region::new(x + a / 2, y + gap, 1, (b - 2 * gap).max(0), AUTO, line)
        } else {
            Region::new(x + gap, y + b / 2, (a - 2 * gap).max(0), 1, AUTO, line)
        });
        hits.push((cut, hit));
    }
    SelectObject(dc, normal);
    DeleteObject(title);
    DeleteObject(small);
    if live {
        with(h, |v| {
            v.panels.hits = hits;
            v.panels.targets = targets;
            v.panels.scroll = scroll;
        })
    }
}

#[test]
fn dated_week_keeps_seven_clickable_rows() {
    let page = Page::parse(BUILTINS[3].as_bytes()).unwrap();
    let mut s = Style::paper();
    s.layout = 4;
    s.bar = 40;
    s.gap = 14;
    s.depth = 1;
    for dpi in [96, 120, 144, 168, 192] {
        let _scale = display::enter(dpi);
        let (w, h) = (px(520), px(360));
        let top = px(s.bar) + layers::extra(&s, h);
        let (mw, mh) = minimum(&page.form.root, &s);
        let bounds = area(px(7), top, w - px(7), h - px(7));
        assert!(mh <= h - px(s.bar + 7) - layers::extra(&s, h) && mw <= bounds.right - bounds.left);
        let mut plan = Plan::default();
        plan.place(&page.form.root, &s, bounds, 0, 1);
        assert_eq!(plan.cells.len(), 7);
        for (_, cell) in plan.cells {
            assert!(cell.bottom - cell.top >= px(s.size + s.gap) + 2 * px(2));
        }
    }
}
