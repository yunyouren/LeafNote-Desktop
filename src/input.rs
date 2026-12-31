//! Native text controls own composition, selection and undo.
use super::*;

thread_local! {
    static COMPOSING: Cell<HWND> = const {Cell::new(nil())};
}

// Windows SDK TOM.h, ITextDocument through Undo. This is a prefix of
// the COM vtable, queried only from our own RichEdit 4.1 control.
mod tom {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::core::{IUnknown_Vtbl, GUID};

    #[repr(C)]
    struct DocumentTable {
        base: IUnknown_Vtbl,
        dispatch: [usize; 4],
        // GetName through EndEditCollection.
        properties_and_edits: [usize; 15],
        undo: unsafe extern "system" fn(*mut c_void, i32, *mut i32) -> i32,
    }

    pub(crate) struct Pause(*mut c_void);
    impl Pause {
        pub(crate) unsafe fn begin(e: HWND) -> Option<Self> {
            const DOCUMENT: GUID = GUID::from_u128(0x8cc497c0_a1df_11ce_8098_00aa0047be5d);
            const SUSPEND: i32 = -9999995;
            let mut ole: *mut c_void = nil();
            SendMessageW(e, WM_USER + 60, 0, (&mut ole as *mut *mut c_void) as isize);
            if ole.is_null() {
                return None;
            }
            let table = &**ole.cast::<*const IUnknown_Vtbl>();
            let mut doc = nil();
            let result = (table.QueryInterface)(ole, &DOCUMENT, &mut doc);
            (table.Release)(ole);
            if result < 0 || doc.is_null() {
                return None;
            }
            let table = &**doc.cast::<*const DocumentTable>();
            if (table.undo)(doc, SUSPEND, nil()) < 0 {
                (table.base.Release)(doc);
                return None;
            }
            Some(Self(doc))
        }
    }
    impl Drop for Pause {
        fn drop(&mut self) {
            const RESUME: i32 = -9999994;
            unsafe {
                let table = &**self.0.cast::<*const DocumentTable>();
                (table.undo)(self.0, RESUME, nil());
                (table.base.Release)(self.0);
            }
        }
    }
}
pub(crate) use tom::Pause as PauseUndo;

pub unsafe fn observe(control: HWND) {
    SetWindowSubclass(control, Some(track), 1, 0);
}

unsafe extern "system" fn track(h: HWND, m: u32, w: usize, l: isize, id: usize, _: usize) -> isize {
    match m {
        WM_MOUSEWHEEL => {
            let parent = GetParent(h);
            let note_editor = V.with_borrow(|views| views.iter().any(|v| v.edit == h));
            if note_editor {
                let _dpi = display::window(parent);
                if editor::preview_wheel(parent, w, l) {
                    return 0;
                }
            }
        }
        WM_IME_STARTCOMPOSITION => COMPOSING.set(h),
        WM_IME_ENDCOMPOSITION | WM_KILLFOCUS | WM_NCDESTROY => {
            if COMPOSING.get() == h {
                COMPOSING.set(nil());
            }
            if m == WM_NCDESTROY {
                RemoveWindowSubclass(h, Some(track), id);
            }
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}

// Ctrl+Shift+Enter belongs to Markdown tasks. Title edits handle Enter separately.
pub unsafe fn finish_key(h: HWND, e: HWND, shift: bool, alt: bool, flags: isize) -> bool {
    if shift || alt || composing(e) || !with(h, |v| v.editing && v.edit == e) {
        return false;
    }
    if flags & (1 << 30) == 0 {
        edit(h, false);
    }
    true
}

// Ignore held command keys without swallowing repeated typing or native undo.
pub fn repeat_command(key: usize, ctrl: bool, markdown: bool, flags: isize) -> bool {
    flags & (1 << 30) != 0
        && (key == 113
            || ctrl
                && (matches!(key, 68 | 69 | 76 | 77 | 78) || markdown && matches!(key, 66 | 73)))
}

#[test]
fn command_repeat_does_not_block_text_or_undo() {
    for key in [68, 69, 76, 77, 78, 66, 73] {
        assert!(!repeat_command(key, true, true, 1));
        assert!(repeat_command(key, true, true, 1 << 30));
        assert!(!repeat_command(key, false, true, 1 << 30));
    }
    assert!(!repeat_command(90, true, true, 1 << 30));
    assert!(repeat_command(113, false, false, 1 << 30));
}

pub fn composing(h: HWND) -> bool {
    !h.is_null() && COMPOSING.get() == h
}

// EM_CHARFROMPOS uses a pointer to client coordinates for RichEdit, not packed words.
pub unsafe fn place(
    e: HWND,
    x: i32,
    y: i32,
    text: &str,
    first: usize,
    wrapped: bool,
    soft_start: usize,
) {
    // Newly shown RichEdit controls can still have their old zero-width line layout.
    InvalidateRect(e, null(), 0);
    UpdateWindow(e);
    let offset = if wrapped {
        // EM_LINEINDEX counts visual lines, including soft wraps.
        SendMessageW(e, 0xbb, first, 0).max(0) as usize
    } else {
        let start = paragraph_start(text, first, soft_start);
        text[..start].encode_utf16().filter(|&u| u != 13).count()
    };
    // Align the viewport before hit testing, including re-entry after a long scroll.
    let line = SendMessageW(e, 0xc9, offset, 0); // EM_LINEFROMCHAR
    let old = SendMessageW(e, 0xce, 0, 0); // EM_GETFIRSTVISIBLELINE
    if line >= 0 && line != old {
        SendMessageW(e, 0xb6, 0, line - old);
    }
    let mut origin = POINT::default();
    SendMessageW(
        e,
        WM_USER + 38,
        (&mut origin as *mut POINT) as usize,
        offset as isize,
    );
    let point = POINT {
        x: x.max(0),
        y: origin.y + y.max(0),
    };
    let pos = SendMessageW(e, WM_USER + 39, 0, (&point as *const POINT) as isize);
    if pos >= 0 {
        SendMessageW(e, 0xb1, pos as usize, pos);
        SendMessageW(e, 0xb7, 0, 0);
    }
}

// DrawText scrolls by paragraph. RichEdit reports visual lines, even for soft wraps.
pub unsafe fn first_row(e: HWND, wrapped: bool) -> (usize, usize) {
    let line = SendMessageW(e, 0xce, 0, 0).max(0) as usize;
    if wrapped || line == 0 {
        return (line, 0);
    }
    let offset = SendMessageW(e, 0xbb, line, 0).max(0) as usize;
    paragraph_at(&contents(e), offset)
}

// Retain the byte position within a long paragraph, without persisting display state.
fn paragraph_at(text: &str, mut units: usize) -> (usize, usize) {
    let mut row = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        for (byte, c) in line.char_indices() {
            if units < c.len_utf16() {
                return (row, byte);
            }
            units -= c.len_utf16();
        }
        if units == 0 || !raw.ends_with('\n') {
            return (row, line.len());
        }
        units -= 1;
        row += 1;
    }
    (row, 0)
}
pub fn paragraph_start(text: &str, row: usize, skip: usize) -> usize {
    let base: usize = text.split_inclusive('\n').take(row).map(str::len).sum();
    if skip == 0 {
        return base;
    }
    let line = text[base..]
        .split('\n')
        .next()
        .unwrap_or_default()
        .trim_end_matches('\r');
    base + if line.is_char_boundary(skip) { skip } else { 0 }
}
#[test]
fn soft_wrap_offsets_survive_line_endings_and_surrogate_pairs() {
    for text in ["第一行\r\n📚甲乙丙", "第一行\n📚甲乙丙"] {
        let (row, skip) = paragraph_at(text, 7);
        assert_eq!((row, skip), (1, 7));
        assert_eq!(&text[paragraph_start(text, row, skip)..], "乙丙");
        assert_eq!(&text[paragraph_start(text, row, 1)..], "📚甲乙丙");
    }
}
// A visible run borrows no note data. Convert its byte index only on click:
// RichEdit counts UTF-16 units and represents each CRLF with one character.
pub struct Target {
    pub area: RECT,
    stops: Box<[i32]>,
    byte: usize,
    skip: usize,
    len: usize,
}
impl Target {
    pub fn new(area: RECT, text: &str, part: &str, skip: usize, len: usize) -> Self {
        // All callers pass a subslice, never the synthetic Markdown bullet.
        let byte = part.as_ptr() as usize - text.as_ptr() as usize;
        Self {
            area,
            stops: Box::default(),
            byte,
            skip,
            len,
        }
    }
    pub fn item(area: RECT, text: &str, part: &str) -> Self {
        Self::new(area, text, part, 0, part.encode_utf16().count())
    }
    pub fn measured(
        area: RECT,
        text: &str,
        part: &str,
        skip: usize,
        units: &[u16],
        widths: &[i32],
    ) -> Self {
        let mut stops = widths.to_vec();
        // Give all UTF-16 units in a visible cluster the same hit threshold.
        // In particular, do not place a caret inside a surrogate pair, a
        // combining accent or an emoji joined by ZWJ.
        let mut end = 0;
        let mut start = 0;
        let mut previous = 0;
        let mut chars = char::decode_utf16(units.iter().copied()).peekable();
        while let Some(unit) = chars.next() {
            let ch = unit.unwrap_or(char::REPLACEMENT_CHARACTER);
            end += ch.len_utf16();
            let joined = ch == '\u{200d}' && end < units.len();
            if joined
                || matches!(
                    chars.peek(),
                    Some(Ok(
                        '\u{300}'..='\u{36f}'
                        | '\u{200d}'
                        | '\u{fe00}'..='\u{fe0f}'
                        | '\u{1f3fb}'..='\u{1f3ff}',
                    ))
                )
            {
                continue;
            }
            let edge = widths[end - 1].max(previous);
            stops[start..end].fill((previous + edge + 1) / 2);
            start = end;
            previous = edge;
        }
        Self {
            stops: stops.into_boxed_slice(),
            ..Self::new(area, text, part, skip, units.len())
        }
    }
    pub fn resolve(&self, text: &str, x: i32) -> Option<Anchor> {
        let prefix = text.get(..self.byte)?;
        let start = prefix.encode_utf16().filter(|&u| u != 13).count() + self.skip;
        let mut anchor = Anchor {
            start,
            end: start + self.len,
            dx: (x - self.area.left).max(0),
        };
        if !self.stops.is_empty() {
            anchor.start += self.stops.partition_point(|&stop| stop <= anchor.dx);
            anchor.end = anchor.start;
        }
        Some(anchor)
    }
}
pub struct Anchor {
    start: usize,
    end: usize,
    dx: i32,
}
impl Anchor {
    pub unsafe fn place(self, e: HWND, first: Option<Anchor>) {
        UpdateWindow(e);
        if let Some(first) = first {
            let line = SendMessageW(e, 0xc9, first.start, 0);
            let old = SendMessageW(e, 0xce, 0, 0);
            if line >= 0 && line != old {
                SendMessageW(e, 0xb6, 0, line - old);
            }
        }
        SendMessageW(e, 0xb1, self.start, self.start as isize);
        SendMessageW(e, 0xb7, 0, 0);
        if self.start == self.end {
            return;
        }
        let mut point = POINT::default();
        SendMessageW(
            e,
            WM_USER + 38,
            (&mut point as *mut POINT) as usize,
            self.start as isize,
        );
        point.x += self.dx;
        point.y += 1;
        let hit = SendMessageW(e, WM_USER + 39, 0, (&point as *const POINT) as isize);
        let pos = (hit.max(0) as usize).clamp(self.start, self.end);
        SendMessageW(e, 0xb1, pos, pos as isize);
        SendMessageW(e, 0xb7, 0, 0);
    }
}

#[test]
fn run_positions_account_for_crlf_astral_characters_and_wraps() {
    let text = "# 📚\r\n\r\n**汉字示例**";
    let hit = Target::new(
        RECT::default(),
        text,
        &text[text.find("汉字").unwrap()..],
        2,
        2,
    );
    let anchor = hit.resolve(text, 0).unwrap();
    assert_eq!((anchor.start, anchor.end), (10, 12));
}

#[test]
fn measured_caret_uses_visible_widths_and_skips_surrogate_interiors() {
    let text = "## 字📚行";
    let units: Vec<_> = text[3..].encode_utf16().collect();
    let hit = Target::measured(
        RECT::default(),
        text,
        &text[3..],
        0,
        &units,
        &[36, 36, 76, 112],
    );
    for (x, expected) in [
        (0, 3),
        (17, 3),
        (18, 4),
        (55, 4),
        (56, 6),
        (93, 6),
        (94, 7),
        (800, 7),
    ] {
        let caret = hit.resolve(text, x).unwrap();
        assert_eq!((caret.start, caret.end), (expected, expected));
    }
}

#[test]
fn measured_click_keeps_combining_marks_and_joined_emoji_together() {
    for group in ["e\u{301}", "☀️", "👩‍💻", "👍🏽"] {
        let text = format!("甲{group}乙");
        let units: Vec<_> = text.encode_utf16().collect();
        let mut widths = vec![20; units.len()];
        widths[0] = 10;
        *widths.last_mut().unwrap() = 30;
        let target = Target::measured(RECT::default(), &text, &text, 0, &units, &widths);
        for x in 5..25 {
            let caret = target.resolve(&text, x).unwrap();
            assert_eq!(caret.start, if x < 15 { 1 } else { units.len() - 1 });
        }
    }
}

pub(crate) struct ListItem<'a> {
    pub indent: &'a str,
    pub marker: &'a str,
    pub body: &'a str,
    pub check: Option<bool>,
}

pub(crate) fn list_item(line: &str) -> Option<ListItem<'_>> {
    let tail = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - tail.len()];
    let marker_end = if tail.starts_with(['-', '*', '+']) {
        1
    } else {
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) || !tail[digits..].starts_with(['.', ')']) {
            return None;
        }
        digits + 1
    };
    let marker = &tail[..marker_end];
    let after = tail[marker_end..].strip_prefix([' ', '\t'])?;
    let (body, check) = match after.as_bytes() {
        [b'[', state @ (b' ' | b'x' | b'X'), b']', rest @ ..]
            if rest.first().is_none_or(|b| *b == b' ' || *b == b'\t') =>
        {
            (after.get(4..).unwrap_or(""), Some(*state != b' '))
        }
        _ => (after, None),
    };
    Some(ListItem {
        indent,
        marker,
        body,
        check,
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Fence(u8, usize);

impl Fence {
    pub fn read(line: &str) -> Option<Self> {
        let line = line.trim_start_matches(' ');
        let mark = *line.as_bytes().first()?;
        if !matches!(mark, b'`' | b'~') {
            return None;
        }
        let count = line.bytes().take_while(|&b| b == mark).count();
        (count >= 3 && (mark != b'`' || !line[count..].contains('`'))).then_some(Self(mark, count))
    }

    pub fn closes(self, line: &str) -> bool {
        let line = line.trim_start_matches(' ');
        let count = line.bytes().take_while(|&b| b == self.0).count();
        count >= self.1 && line[count..].trim().is_empty()
    }
}

pub(crate) fn rule(line: &str) -> bool {
    let Some(mark @ (b'-' | b'*' | b'_')) = line.trim_start().bytes().next() else {
        return false;
    };
    let mut marks = 0;
    for b in line.bytes() {
        match b {
            b if b == mark => marks += 1,
            b' ' | b'\t' => {}
            _ => return false,
        }
    }
    marks >= 3
}

#[derive(Clone, Copy)]
enum ListCommand {
    Continue,
    Indent,
    Outdent,
    Toggle,
}

struct ListEdit {
    original: std::ops::Range<usize>,
    text: String,
    selection: std::ops::Range<usize>,
}

fn list_edit(text: &str, start: usize, end: usize, command: ListCommand) -> Option<ListEdit> {
    let from = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let end_row = if end > start && text.as_bytes()[end - 1] == b'\n' {
        end - 1
    } else {
        end
    };
    let to = text[end_row..]
        .find('\n')
        .map_or(text.len(), |i| end_row + i);
    let mut fence: Option<Fence> = None;
    for line in text[..from].lines() {
        fence = match fence {
            Some(open) if open.closes(line) => None,
            Some(open) => Some(open),
            None => Fence::read(line),
        };
    }
    if fence.is_some() {
        return None;
    }
    let lines = &text[from..to];
    let mut edit = ListEdit {
        original: from..to,
        text: String::new(),
        selection: start..end,
    };
    if matches!(command, ListCommand::Continue) {
        if start != end || rule(lines) {
            return None;
        }
        let item = list_item(lines)?;
        if start < to - item.body.len() {
            return None;
        }
        if item.body.trim().is_empty() {
            edit.selection = from..from;
        } else {
            let marker = if item.marker.len() > 1 {
                let (digits, punctuation) = item.marker.split_at(item.marker.len() - 1);
                let next = (digits.parse::<u32>().ok()? + 1).min(999_999_999);
                format!("{next}{punctuation}")
            } else {
                item.marker.to_owned()
            };
            edit.original = start..start;
            edit.text = format!(
                "\n{}{marker} {}",
                item.indent,
                if item.check.is_some() { "[ ] " } else { "" }
            );
            let caret = start + edit.text.len();
            edit.selection = caret..caret;
        }
        return Some(edit);
    }

    let mut delta = 0isize;
    let mut row_start = from;
    for line in lines.split('\n') {
        if rule(line) {
            return None;
        }
        let item = list_item(line)?;
        let change = match command {
            ListCommand::Indent => Some((0, 0, "    ")),
            ListCommand::Outdent => {
                let count = item
                    .indent
                    .bytes()
                    .take(4)
                    .position(|b| b == b'\t')
                    .map_or_else(|| item.indent.len().min(4), |i| i + 1);
                (count > 0).then_some((0, count, ""))
            }
            ListCommand::Toggle => {
                let at = item.indent.len() + item.marker.len() + 1;
                Some(match item.check {
                    Some(checked) => (at + 1, at + 2, if checked { " " } else { "x" }),
                    None => (at, at, "[ ] "),
                })
            }
            ListCommand::Continue => unreachable!(),
        };
        if row_start != from {
            edit.text.push('\n');
        }
        if let Some((left, right, replacement)) = change {
            edit.text.push_str(&line[..left]);
            edit.text.push_str(replacement);
            edit.text.push_str(&line[right..]);
            let shift = replacement.len() as isize - (right - left) as isize;
            for (original, adjusted) in [
                (start, &mut edit.selection.start),
                (end, &mut edit.selection.end),
            ] {
                let left = row_start + left;
                let right = row_start + right;
                if original >= right {
                    *adjusted = adjusted.checked_add_signed(shift)?;
                } else if original > left {
                    *adjusted = left.checked_add_signed(delta)? + replacement.len();
                }
            }
            delta += shift;
        } else {
            edit.text.push_str(line);
        }
        row_start += line.len() + 1;
    }
    if edit.text == lines {
        return None;
    }
    Some(edit)
}

fn utf16_byte(text: &str, mut units: usize) -> Option<usize> {
    for (byte, c) in text.char_indices() {
        if units == 0 {
            return Some(byte);
        }
        units = units.checked_sub(c.len_utf16())?;
    }
    (units == 0).then_some(text.len())
}

pub unsafe fn markdown_key(e: HWND, key: usize, ctrl: bool, shift: bool, flags: isize) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    if composing(e) || GetKeyState(18) < 0 {
        return false;
    }
    let command = match (key, ctrl, shift) {
        (13, false, false) => ListCommand::Continue,
        (9, false, false) => ListCommand::Indent,
        (9, false, true) => ListCommand::Outdent,
        (13, true, true) => ListCommand::Toggle,
        _ => return false,
    };
    let (mut start, mut end) = (0u32, 0u32);
    SendMessageW(
        e,
        0xb0,
        (&mut start as *mut u32) as usize,
        (&mut end as *mut u32) as isize,
    );
    let text = contents(e).replace("\r\n", "\n").replace('\r', "\n");
    let Some(start) = utf16_byte(&text, start as usize) else {
        return false;
    };
    let Some(end) = utf16_byte(&text, end as usize) else {
        return false;
    };
    let Some(edit) = list_edit(&text, start, end, command) else {
        return matches!(command, ListCommand::Toggle)
            || matches!(command, ListCommand::Indent | ListCommand::Outdent)
                && text[start..end].contains('\n');
    };
    if flags & (1 << 30) != 0 && !matches!(command, ListCommand::Continue) {
        return true;
    }
    let old_start = text[..edit.original.start].encode_utf16().count();
    let old_end = old_start + text[edit.original.clone()].encode_utf16().count();
    let mut updated = text;
    updated.replace_range(edit.original, &edit.text);
    let new_start = updated[..edit.selection.start].encode_utf16().count();
    let new_end = new_start + updated[edit.selection].encode_utf16().count();
    const EM_STOPGROUPTYPING: u32 = WM_USER + 88;
    SendMessageW(e, EM_STOPGROUPTYPING, 0, 0);
    SendMessageW(e, 0xb1, old_start, old_end as isize);
    SendMessageW(e, 0xc2, 1, wide(&edit.text).as_ptr() as isize);
    SendMessageW(e, 0xb1, new_start, new_end as isize);
    SendMessageW(e, EM_STOPGROUPTYPING, 0, 0);
    SendMessageW(e, 0xb7, 0, 0);
    true
}

#[test]
fn markdown_list_commands_preserve_selections_and_skip_code() {
    let ordered = "    9. [X] 中文📚";
    let edit = list_edit(ordered, ordered.len(), ordered.len(), ListCommand::Continue).unwrap();
    assert_eq!(edit.text, "\n    10. [ ] ");
    let empty = "    9. [ ] ";
    let edit = list_edit(empty, empty.len(), empty.len(), ListCommand::Continue).unwrap();
    assert_eq!(edit.original, 0..empty.len());
    assert_eq!(edit.selection, 0..0);
    let text = "- 中文\n+ 📚\n正文";
    let end = text.find("正文").unwrap();
    let edit = list_edit(text, 2, end, ListCommand::Indent).unwrap();
    assert_eq!(edit.text, "    - 中文\n    + 📚");
    assert_eq!(edit.selection, 6..end + 8);
    let prev = format!("{}\n正文", edit.text);
    let back = list_edit(
        &prev,
        edit.selection.start,
        edit.selection.end,
        ListCommand::Outdent,
    )
    .unwrap();
    assert_eq!(back.text, "- 中文\n+ 📚");
    assert_eq!(back.selection, 2..end);
    let edit = list_edit("- [X] 中文", 6, 6, ListCommand::Toggle).unwrap();
    assert_eq!(edit.text, "- [ ] 中文");
    for code in ["~~~~lang\n- code", "```rust\n- code", "- - -"] {
        assert!(list_edit(code, code.len(), code.len(), ListCommand::Continue).is_none());
    }
}

#[test]
fn rich_edit_list_change_is_one_undo_step_and_defers_composition() {
    unsafe {
        let library = LoadLibraryW(w!("Msftedit.dll"));
        assert!(!library.is_null());
        let e = CreateWindowExW(
            0,
            w!("RICHEDIT50W"),
            null(),
            WS_POPUP | ES_MULTILINE as u32,
            0,
            0,
            100,
            100,
            nil(),
            nil(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!e.is_null());
        observe(e);
        SendMessageW(e, WM_USER + 89, 2, 0);
        SetWindowTextW(e, wide("介绍\r\n- [x] 中文📚").as_ptr());
        let caret = "介绍\n- [x] 中文📚".encode_utf16().count();
        SendMessageW(e, 0xb1, caret, caret as isize);
        SendMessageW(e, WM_IME_STARTCOMPOSITION, 0, 0);
        assert!(!markdown_key(e, 13, false, false, 0));
        SendMessageW(e, WM_IME_ENDCOMPOSITION, 0, 0);
        assert!(markdown_key(e, 13, false, false, 0));
        assert_eq!(
            contents(e).replace("\r\n", "\n"),
            "介绍\n- [x] 中文📚\n- [ ] "
        );
        assert_ne!(SendMessageW(e, 0xc7, 0, 0), 0); // EM_UNDO
        assert_eq!(contents(e).replace("\r\n", "\n"), "介绍\n- [x] 中文📚");
        assert_ne!(SendMessageW(e, WM_USER + 84, 0, 0), 0); // EM_REDO
        assert_eq!(
            contents(e).replace("\r\n", "\n"),
            "介绍\n- [x] 中文📚\n- [ ] "
        );
        DestroyWindow(e);
    }
}
