use super::*;
#[derive(Debug, PartialEq, Clone, Copy)]
enum Mark {
    Plain,
    Bold,
    Italic,
    Strike,
    Code,
    Highlight,
}
fn spans(mut line: &str) -> Vec<(Mark, &str)> {
    let mut out = vec![];
    while !line.is_empty() {
        let n = line.find(['*', '~', '`', '=']).unwrap_or(line.len());
        if n > 0 {
            out.push((Mark::Plain, &line[..n]));
            line = &line[n..];
            continue;
        }
        let mut matched = false;
        for (token, mark) in [
            ("==", Mark::Highlight),
            ("**", Mark::Bold),
            ("~~", Mark::Strike),
            ("`", Mark::Code),
            ("*", Mark::Italic),
        ] {
            if let Some(after) = line.strip_prefix(token) {
                if let Some((body, rest)) = after.split_once(token) {
                    if !body.is_empty() {
                        out.push((mark, body));
                        line = rest;
                        matched = true;
                        break;
                    }
                }
            }
        }
        if !matched {
            out.push((Mark::Plain, &line[..1]));
            line = &line[1..];
        }
    }
    out
}
pub fn heading(text: &str) -> Option<&str> {
    text.lines()
        .next()?
        .strip_prefix("# ")
        .map(str::trim)
        .filter(|v| !v.is_empty())
}
pub fn plain(text: &str) -> String {
    spans(text).into_iter().map(|(_, s)| s).collect()
}
fn block(line: &str) -> (&str, &str, i32, bool) {
    for (prefix, bullet, extra, strong) in [
        ("###### ", "", 0, true),
        ("##### ", "", 0, true),
        ("#### ", "", 0, true),
        ("### ", "", 1, true),
        ("## ", "", 3, true),
        ("# ", "", 5, true),
        ("> ", "│  ", 0, false),
    ] {
        if let Some(body) = line.strip_prefix(prefix) {
            return (bullet, body, extra, strong);
        }
    }
    ("", line, 0, false)
}
pub unsafe fn draw(
    h: HWND,
    dc: HDC,
    s: &Style,
    text: &str,
    skip: bool,
    left: i32,
    right: i32,
    bottom: i32,
    start: i32,
    scroll: usize,
    regions: &mut Vec<Region>,
    md: bool,
    boxes: &mut Vec<(i32, i32, bool)>,
    targets: &mut Vec<input::Target>,
    preview_bg: Option<u32>,
) -> usize {
    let prior_targets = targets.len();
    let mut y = start;
    let mut offset = 0;
    let mut hits = vec![];
    let mut fonts = std::collections::HashMap::new();
    let orig = GetCurrentObject(dc, OBJ_FONT as u32);
    let mut row = 0;
    let mut widths = Vec::<i32>::new();
    let mut used = 0;
    let mut lines = text.split_inclusive('\n').peekable();
    if skip {
        offset = lines.next().unwrap_or_default().len();
    }
    if lines.peek().is_none() {
        if preview_bg.is_none() {
            label(dc, "点击输入…", left, y, right, px(28), DT_SINGLELINE);
        }
    }
    let mut previous_task = false;
    let mut fence: Option<input::Fence> = None;
    'outer: for raw in lines {
        let line = raw.trim_end_matches(['\r', '\n']);
        let code = md && fence.is_some();
        let closes = fence.is_some_and(|open| open.closes(line));
        let opens = if md && !code {
            input::Fence::read(line)
        } else {
            None
        };
        if closes || opens.is_some() {
            fence = opens;
            offset += raw.len();
            continue;
        }
        let divider = md && !code && input::rule(line);
        let list = if md && !code && !divider {
            input::list_item(line)
        } else {
            None
        };
        let mut number = String::new();
        let (bullet, body, extra, heading) = if let Some(item) = &list {
            let bullet = if item.check.is_some() {
                ""
            } else if item.marker.len() == 1 {
                "•  "
            } else {
                number.push_str(item.marker);
                number.push_str("  ");
                &number
            };
            (bullet, item.body, 0, false)
        } else if divider {
            ("", "", 0, false)
        } else if md && !code {
            block(line)
        } else {
            ("", line, 0, false)
        };
        let level = line.bytes().take_while(|c| *c == 35).count().clamp(1, 6) - 1;
        let quote = md && !code && line.starts_with("> ");
        let size = if heading && s.heading_size[level] != 0 {
            s.heading_size[level]
        } else {
            s.size + extra
        };
        let line_height = px(size + s.gap);
        let check = list.as_ref().and_then(|item| item.check);
        let task = check.is_some();
        if row >= scroll && row > 0 && (quote || task && !previous_task) {
            y += px(s.gap / 2);
        }
        previous_task = task;
        let indent = list.as_ref().map_or(0, |item| {
            item.indent.bytes().fold(
                0i32,
                |n, c| {
                    if c == b'\t' {
                        (n / 4 + 1) * 4
                    } else {
                        n + 1
                    }
                },
            )
        });
        let line_left = left + (indent.saturating_mul(px(4))).min((right - left - px(48)).max(0));
        let mut x = line_left;
        let mut hidden = row < scroll;
        if let (Some(checked), Some(item)) = (check.filter(|_| !hidden), &list) {
            if preview_bg.is_none() {
                hits.push((
                    RECT {
                        left: x,
                        top: y,
                        right: x + px(24),
                        bottom: y + line_height,
                    },
                    offset + item.indent.len() + item.marker.len() + 2,
                ));
            }
            boxes.push((x, y + line_height / 2, checked));
        }
        let checked = check.unwrap_or(false);
        if task {
            x += px(26);
        }
        if divider && !hidden {
            if preview_bg.is_some() {
                editor::fill(
                    dc,
                    RECT {
                        left,
                        right,
                        top: y + line_height / 2,
                        bottom: y + line_height / 2 + px(1),
                    },
                    tint(s.quote_line, s.ink),
                );
            } else {
                regions.push(Region::new(
                    left,
                    y + line_height / 2,
                    right - left,
                    px(1),
                    AUTO,
                    tint(s.quote_line, s.ink),
                ));
            }
        }
        for (index, (mark, part)) in std::iter::once((Mark::Plain, bullet))
            .chain(if code {
                vec![(Mark::Code, body)]
            } else if md {
                spans(body)
            } else {
                vec![(Mark::Plain, body)]
            })
            .enumerate()
        {
            if part.is_empty() {
                continue;
            }

            let strike = mark == Mark::Strike || checked && s.done_strike;
            let key = (
                size,
                heading && s.heading_bold[level] || mark == Mark::Bold,
                mark == Mark::Italic,
                mark == Mark::Code,
                strike,
            );
            let f = fonts.entry(key).or_insert_with(|| {
                let mut face = s.clone();
                face.bold |= key.1;
                face.italic |= key.2;
                if key.3 {
                    face.face = s.code_face.clone();
                }
                typeface(&face, size, false, strike)
            });
            SelectObject(dc, *f);
            let chars: Vec<u16> = part.encode_utf16().collect();
            let mut rest = &chars[..];
            while !rest.is_empty() {
                // Reserve breathing room on both sides of inline code, including wraps.
                let pad = if mark == Mark::Code && s.code_bg < AUTO && right - left > px(size + 6) {
                    px(3)
                } else {
                    0
                };
                let mut fit = 0;
                let mut extent: SIZE = zeroed();
                let limit = rest.len().min(2048);
                let measure = !hidden && index != 0 && preview_bg.is_none();
                let advances = if measure {
                    widths.resize(limit, 0);
                    widths.as_mut_ptr()
                } else {
                    nil()
                };
                GetTextExtentExPointW(
                    dc,
                    rest.as_ptr(),
                    limit as i32,
                    (right - x - 2 * pad).max(0),
                    &mut fit,
                    advances,
                    &mut extent,
                );
                let mut n = fit.max(0) as usize;
                if n > 0 && matches!(rest[n - 1], 0xd800..=0xdbff) {
                    n -= 1;
                }
                if n == 0 && x == line_left {
                    n = if matches!(rest[0], 0xd800..=0xdbff) {
                        2
                    } else {
                        1
                    };
                    if measure {
                        // A forced, over-wide character has no fitted advance.
                        widths[..n].fill(right - x);
                    }
                }
                if n > 0 {
                    GetTextExtentPoint32W(dc, rest.as_ptr(), n as i32, &mut extent);
                    if !hidden {
                        if index != 0 && preview_bg.is_none() {
                            targets.push(input::Target::measured(
                                RECT {
                                    left: x + pad,
                                    top: y,
                                    right,
                                    bottom: (y + line_height).min(bottom),
                                },
                                text,
                                part,
                                chars.len() - rest.len(),
                                &rest[..n],
                                &widths[..n],
                            ));
                        }
                        let color = match mark {
                            Mark::Bold => s.strong,
                            Mark::Italic => s.em,
                            Mark::Code => s.code,
                            _ if heading => s.heading_color[level],
                            _ if quote && part == bullet => tint(s.quote_line, s.quote),
                            _ if quote => s.quote,
                            _ if checked => s.done_ink,
                            _ => AUTO,
                        };
                        let fill = match mark {
                            Mark::Highlight => s.highlight,
                            Mark::Code => s.code_bg,
                            _ if quote => s.quote_bg,
                            _ => AUTO,
                        };
                        let target = match mark {
                            Mark::Code => 23,
                            Mark::Highlight => 22,
                            Mark::Bold => 20,
                            Mark::Italic => 21,
                            _ if heading => 11 + level as i32,
                            _ if quote => 24,
                            _ => 0,
                        };
                        if target != 0 || color < AUTO || fill < AUTO {
                            let mut zone =
                                Region::new(x, y, extent.cx + 2 * pad, line_height, color, fill);
                            zone.target = target;
                            if matches!(mark, Mark::Code | Mark::Highlight) {
                                let inset = px(2).min((line_height - px(size)).max(0) / 2);
                                zone.j += inset;
                                zone.h -= 2 * inset;
                                zone.radius =
                                    px(if mark == Mark::Code { s.code_radius } else { 3 });
                            }
                            if preview_bg.is_some() {
                                if fill < AUTO {
                                    editor::round(
                                        dc,
                                        RECT {
                                            left: zone.i,
                                            top: zone.j,
                                            right: zone.i + zone.w,
                                            bottom: zone.j + zone.h,
                                        },
                                        fill,
                                        zone.radius,
                                    );
                                }
                            } else {
                                regions.push(zone);
                            }
                        }
                        if let Some(bg) = preview_bg {
                            let color = tint(color, s.ink);
                            let backing = tint(fill, bg);
                            SetTextColor(
                                dc,
                                rgb(if dark(color) == dark(backing) {
                                    ink(backing)
                                } else {
                                    color
                                }),
                            );
                        }
                        TextOutW(
                            dc,
                            x + pad,
                            y + (line_height - extent.cy) / 2,
                            rest.as_ptr(),
                            n as i32,
                        );
                    }
                    x += extent.cx + 2 * pad;
                    rest = &rest[n..];
                }
                if !rest.is_empty() {
                    row += 1;
                    if !hidden {
                        if s.kind == 5 && preview_bg.is_none() {
                            paper_rules(
                                regions,
                                s,
                                left,
                                right,
                                y,
                                (y + line_height).min(bottom),
                                line_height,
                            );
                        }
                        y += line_height;
                    }
                    hidden = row < scroll;
                    x = line_left;
                    if y >= bottom {
                        break 'outer;
                    }
                }
            }
        }
        if !hidden {
            if s.kind == 5 && preview_bg.is_none() {
                paper_rules(
                    regions,
                    s,
                    left,
                    right,
                    y,
                    (y + line_height).min(bottom),
                    line_height,
                );
            }
            y += line_height;
            if !code {
                y += px(s.paragraph);
            }
            used += 1;
        }
        row += 1;
        offset += raw.len();
        if y >= bottom {
            break;
        }
    }
    if s.kind == 5 && preview_bg.is_none() && (used > 0 || scroll == 0) {
        paper_rules(regions, s, left, right, y, bottom, px(s.size + s.gap));
    }
    SelectObject(dc, orig);
    for f in fonts.values() {
        DeleteObject(*f);
    }
    if preview_bg.is_none() {
        with(h, |v| v.hits = hits);
    }
    if used == 0 && row <= scroll && scroll > 0 {
        let last = row.saturating_sub(1);
        if preview_bg.is_none() {
            with(h, |v| v.scroll = last);
        }
        targets.truncate(prior_targets);
        return draw(
            h, dc, s, text, skip, left, right, bottom, start, last, regions, md, boxes, targets,
            preview_bg,
        );
    }
    scroll
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese() {
        assert_eq!(heading("# 今日计划\r\n内容"), Some("今日计划"));
        assert_eq!(
            plain("**重点** *斜体* ~~完成~~ `示例`"),
            "重点 斜体 完成 示例"
        );
        assert_eq!(plain("未配对 **内容"), "未配对 **内容");
    }
    #[test]
    fn tasks() {
        assert_eq!(input::list_item("- [ ] 测试").unwrap().body, "测试");
        assert_eq!(block("## 结果").2, 3);
        assert_eq!(heading("#123"), None);
    }
}
