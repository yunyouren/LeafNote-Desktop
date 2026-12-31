//! The portable tree never owns note text. Cells are numbered in depth-first order.
use super::*;
mod paint;
pub(super) use paint::{adapt, draw};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Text,
    Markdown,
    Todo,
    Board,
    Day,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Face {
    name: String,
    size: i32,
    bold: bool,
    italic: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    #[serde(skip_serializing_if = "Option::is_none")]
    font: Option<Face>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill: Option<String>,
}
impl Look {
    fn color(t: &str) -> Option<u32> {
        let hex = t.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok()
    }
    fn valid(&self) -> bool {
        self.font.as_ref().is_none_or(|f| {
            (12..=36).contains(&f.size) && valid_title(&f.name) && f.name.chars().count() <= 31
        }) && [&self.ink, &self.fill]
            .into_iter()
            .flatten()
            .all(|c| Self::color(c).is_some())
    }
    fn apply(&self, s: &mut Style) {
        if let Some(f) = &self.font {
            s.face = f.name.clone();
            s.size = f.size;
            s.bold = f.bold;
            s.italic = f.italic
        }
        if let Some(c) = self.ink.as_deref().and_then(Self::color) {
            s.ink = c
        }
        if let Some(c) = self.fill.as_deref().and_then(Self::color) {
            s.bg = c
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Node {
    Cell {
        title: String,
        kind: Kind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look: Option<Look>,
    },
    Split {
        axis: Axis,
        ratio: u8,
        first: Box<Node>,
        second: Box<Node>,
    },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Template {
    version: u8,
    name: String,
    root: Node,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Page {
    form: Template,
    texts: Vec<String>,
    #[serde(default)]
    selected: usize,
}
impl Node {
    fn count(&self) -> usize {
        match self {
            Self::Cell { .. } => 1,
            Self::Split { first, second, .. } => first.count() + second.count(),
        }
    }
    fn valid(&self, depth: u8) -> bool {
        depth <= 6
            && match self {
                Self::Cell { title, look, .. } => {
                    valid_title(title) && look.as_ref().is_none_or(Look::valid)
                }
                Self::Split {
                    ratio,
                    first,
                    second,
                    ..
                } => (10..=90).contains(ratio) && first.valid(depth + 1) && second.valid(depth + 1),
            }
    }
    fn leaf(&mut self, i: usize) -> &mut Self {
        match self {
            Self::Cell { .. } => self,
            Self::Split { first, second, .. } => {
                let n = first.count();
                if i < n {
                    first.leaf(i)
                } else {
                    second.leaf(i - n)
                }
            }
        }
    }
    fn cell(&self, i: usize) -> (&str, Kind, Option<&Look>) {
        match self {
            Self::Cell { title, kind, look } => (title, *kind, look.as_ref()),
            Self::Split { first, second, .. } => {
                let n = first.count();
                if i < n {
                    first.cell(i)
                } else {
                    second.cell(i - n)
                }
            }
        }
    }
    fn merge(&mut self, i: usize) -> Option<usize> {
        let Self::Split { first, second, .. } = self else {
            return None;
        };
        let n = first.count();
        if n == 1 && second.count() == 1 {
            *self = *first.clone();
            return Some(0);
        }
        if i < n {
            first.merge(i)
        } else {
            second.merge(i - n).map(|j| j + n)
        }
    }
    fn adjust(&mut self, tag: usize, ratio: u8) {
        if let Self::Split {
            ratio: r,
            first,
            second,
            ..
        } = self
        {
            if tag == 1 {
                *r = ratio
            } else if tag & 1 == 0 {
                first.adjust(tag >> 1, ratio)
            } else {
                second.adjust(tag >> 1, ratio)
            }
        }
    }
}
fn valid_title(t: &str) -> bool {
    !t.trim().is_empty() && t.chars().count() <= 32 && !t.chars().any(char::is_control)
}
impl Page {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 32768 {
            return None;
        }
        let form: Template =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).ok()?;
        let n = form.root.count();
        if form.version != 1 || !valid_title(&form.name) || n > 12 || !form.root.valid(0) {
            return None;
        }
        Some(Self {
            form,
            texts: vec![String::new(); n],
            selected: 0,
        })
    }
    #[cfg(feature = "creator")]
    pub fn sample(&mut self) {
        for (i, t) in self.texts.iter_mut().enumerate() {
            *t = match self.form.root.cell(i).0 {
                "重要且紧急" => "提交论文\r\n☑ 回复导师",
                "重要不紧急" => "阅读文献\r\n整理笔记",
                "紧急不重要" => "取快递\r\n预约会议室",
                "其他事项" => "整理桌面\r\n备份照片",
                "关键词" => "比例\r\n积分\r\n微分",
                "笔记" => "比例项响应当前误差\r\n积分项累积历史误差\r\n微分项反映变化趋势",
                "总结" => "调参时注意响应速度与稳定性。",
                "待处理" => "补充文献\r\n核对公式",
                "进行中" => "整理图表",
                "已完成" => "实验设计",
                "周一" => "☑ 组会汇报",
                "周二" => "☑ 补做实验",
                "周三" => "阅读文献",
                "周四" => "整理数据",
                "周五" => "提交初稿",
                "周六" => "去看展",
                "周日" => "复盘",
                "核心概念" => "鲁棒性\r\n参数扰动",
                "方法与发现" => "对比 **三种算法** 的收敛速度。\r\n低噪声下差异更明显。",
                "局限" => "仅验证了仿真数据",
                "下一步" => "复现实验",
                _ => "记录一条想法",
            }
            .into()
        }
    }
    pub fn valid(&self) -> bool {
        self.form.root.count() == self.texts.len()
            && self.form.root.valid(0)
            && self.texts.len() <= 12
            && self.selected < self.texts.len()
    }
    pub fn name(&self) -> &str {
        &self.form.name
    }
    pub fn title(&self) -> &str {
        self.form.root.cell(self.selected).0
    }
    pub fn search(&self) -> String {
        self.texts
            .iter()
            .enumerate()
            .map(|(i, t)| format!("{}\n{}", self.form.root.cell(i).0, t))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn divide(&mut self, axis: Axis) -> bool {
        let i = self.selected;
        let mut tree = self.form.root.clone();
        let node = tree.leaf(i);
        *node = Node::Split {
            axis,
            ratio: 50,
            first: Box::new(node.clone()),
            second: Box::new(Node::Cell {
                title: "新分区".into(),
                kind: Kind::Text,
                look: None,
            }),
        };
        if tree.count() > 12 || !tree.valid(0) {
            return false;
        }
        self.form.root = tree;
        self.texts.insert(i + 1, String::new());
        self.selected = i + 1;
        true
    }
    fn combine(&mut self) -> bool {
        let Some(i) = self.form.root.merge(self.selected) else {
            return false;
        };
        let other = self.texts.remove(i + 1);
        if !other.is_empty() {
            if !self.texts[i].is_empty() {
                self.texts[i].push_str("\r\n")
            }
            self.texts[i].push_str(&other);
        }
        self.selected = i;
        true
    }
    fn transfer(&mut self, i: usize, line: usize, j: usize) {
        if i == j || self.form.root.cell(j).1 != Kind::Board {
            return;
        }
        let mut lines = self.texts[i].split('\n').collect::<Vec<_>>();
        if line >= lines.len() {
            return;
        }
        let item = lines.remove(line).trim_end_matches('\r').to_owned();
        self.texts[i] = lines.join("\n").trim_end_matches('\r').to_string();
        if !self.texts[j].is_empty() && !self.texts[j].ends_with('\n') {
            self.texts[j].push_str("\r\n")
        }
        self.texts[j].push_str(&item);
        self.selected = j;
    }
}
impl Note {
    pub fn page(&self) -> Option<&Page> {
        self.active.checked_sub(1).and_then(|i| self.pages.get(i))
    }
    fn page_mut(&mut self) -> Option<&mut Page> {
        self.active
            .checked_sub(1)
            .and_then(|i| self.pages.get_mut(i))
    }
}
pub(super) const BUILTINS: [&str; 4] = [
    include_str!("../../leafnote-theme-creator/assets/layouts/四方格.leaflayout"),
    include_str!("../../leafnote-theme-creator/assets/layouts/康奈尔.leaflayout"),
    include_str!("../../leafnote-theme-creator/assets/layouts/看板.leaflayout"),
    include_str!("../../leafnote-theme-creator/assets/layouts/周计划.leaflayout"),
];

#[derive(Clone, Copy)]
enum Hit {
    Title(usize),
    Body(usize),
    Text(usize, usize),
    Toggle(usize, usize),
    Mark(usize, usize),
    Tab(usize),
    Append(usize),
    Card(usize, usize),
    Move(usize, usize, usize),
    Divider(Axis, usize, i32, i32),
}
struct Session {
    plain: String,
    todo: bool,
    md: bool,
    title: bool,
}
#[derive(Default)]
pub(crate) struct State {
    hits: Vec<(RECT, Hit)>,
    targets: Vec<input::Target>,
    drag: Option<Hit>,
    session: Option<Session>,
    scroll: [usize; 12],
    target: Option<usize>,
}
impl State {
    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(_, k)| *k)
    }
}
fn index(hit: Hit) -> Option<usize> {
    match hit {
        Hit::Title(i)
        | Hit::Body(i)
        | Hit::Text(i, _)
        | Hit::Toggle(i, _)
        | Hit::Mark(i, _)
        | Hit::Append(i)
        | Hit::Card(i, _)
        | Hit::Move(i, ..) => Some(i),
        _ => None,
    }
}
pub fn active(h: HWND) -> bool {
    with(h, |v| v.n.page().is_some())
}
pub fn caption(h: HWND) -> Option<String> {
    with(h, |v| {
        v.n.page().map(|p| match &v.panels.session {
            Some(s) if s.title => "修改分区名称".into(),
            Some(_) => p.title().into(),
            None if !v.n.title.is_empty() => v.n.title.clone(),
            None => p.name().into(),
        })
    })
}
// RichEdit returns CRLF even for unchanged LF input. Keep the original bytes
// for unchanged lines, including a final newline, when taking a snapshot.
fn preserve_breaks(original: &str, mut live: String) -> String {
    if live != original
        && original.ends_with('\n') == live.ends_with('\n')
        && original.lines().eq(live.lines())
    {
        original.clone_into(&mut live);
    }
    live
}

unsafe fn plain_text(h: HWND) -> String {
    let live = contents(with(h, |v| v.edit));
    with(h, |v| preserve_breaks(&v.n.text, live))
}

fn write_cell(n: &mut Note, s: &Session, value: String) {
    n.todo = s.todo;
    n.markdown = s.md;
    n.text = s.plain.clone();
    if let Some(p) = n.page_mut() {
        if s.title {
            let t = value
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(32)
                .collect::<String>();
            if valid_title(&t) {
                if let Node::Cell { title, .. } = p.form.root.leaf(p.selected) {
                    *title = t
                }
            }
        } else {
            p.texts[p.selected] = preserve_breaks(&p.texts[p.selected], value)
        }
    }
}
pub fn snapshot(v: &View, value: String) -> Note {
    let mut n = v.n.clone();
    n.files.remember(v.scroll);
    // A linked document temporarily occupies the same RichEdit as the local note.
    if let Some(original) = &v.reader.original {
        n.text = preserve_breaks(&n.text, original.clone());
        return n;
    }
    if let Some(s) = &v.panels.session {
        write_cell(&mut n, s, value)
    } else {
        n.text = preserve_breaks(&n.text, value)
    }
    n
}
unsafe fn replace(e: HWND, t: &str) {
    SendMessageW(e, 0xb1, 0, -1);
    SendMessageW(e, 0xc2, 0, wide(t).as_ptr() as isize);
    SendMessageW(e, 0xcd, 0, 0);
}
unsafe fn begin(h: HWND, title: bool, append: bool) {
    if with(h, |v| v.n.fold || v.editing) {
        return;
    }
    let e = with(h, |v| v.edit);
    let plain = plain_text(h);
    let mut value = with(h, |v| {
        let p = v.n.page().unwrap();
        let kind = p.form.root.cell(p.selected).1;
        let value = if title {
            p.title().into()
        } else {
            p.texts[p.selected].clone()
        };
        v.panels.session = Some(Session {
            plain,
            md: v.n.markdown,
            todo: v.n.todo,
            title,
        });
        v.n.markdown = !title && kind == Kind::Markdown;
        v.n.todo = !title && matches!(kind, Kind::Todo | Kind::Day);
        value
    });
    if append && !value.is_empty() && !value.ends_with('\n') {
        value.push_str("\r\n")
    }
    replace(e, &value);
    editor::sync_editor(h);
    edit(h, true);
    if append {
        SendMessageW(e, 0xb1, i32::MAX as usize, i32::MAX as isize);
        SendMessageW(e, 0xb7, 0, 0);
    }
    if title {
        SendMessageW(e, 0xb1, 0, -1);
    }
}
pub unsafe fn finish(h: HWND) {
    let Some((e, s)) = with(h, |v| v.panels.session.take().map(|s| (v.edit, s))) else {
        return;
    };
    let value = contents(e);
    with(h, |v| write_cell(&mut v.n, &s, value));
    replace(e, &s.plain);
    editor::sync_editor(h);
    dirty();
}
unsafe fn fit_first_use(h: HWND, id: i32) {
    let r = rect(h);
    let s = style(h);
    let (w, ht) = match id {
        403 => (540, 265),
        404 => (320, s.bar + 7 * ((s.size + s.gap).max(24) + 14) + 12),
        402 => (410, 300),
        _ => (400, 285),
    };
    let size = (r.right.max(px(w)), r.bottom.max(px(ht)));
    if size != (r.right, r.bottom) {
        display::position(h, Some(size));
    }
}
// Shared by live commands and the detached settings transaction.
pub(super) fn select_builtin(n: &mut Note, id: i32, original: &str) -> bool {
    if id == 400 {
        n.active = 0;
        return false;
    }
    let mut page = Page::parse(BUILTINS[(id - 401) as usize].as_bytes()).unwrap();
    if let Some(i) = n.pages.iter().position(|a| a.name() == page.name()) {
        n.active = i + 1;
        return false;
    }
    page.texts[if id == 402 { 1 } else { 0 }] = original.to_owned();
    n.pages.push(page);
    n.active = n.pages.len();
    true
}
pub unsafe fn choose(h: HWND, id: i32) {
    edit(h, false);
    if (419..=422).contains(&id) {
        let mut s = style(h);
        with(h, |v| {
            let p = v.n.page().unwrap();
            if let Some(look) = p.form.root.cell(p.selected).2 {
                look.apply(&mut s)
            }
        });
        match id {
            419 => {
                if !pick_font(h, &mut s, false) {
                    return;
                }
            }
            420 => {
                if !pick_color(h, &mut s.ink) {
                    return;
                }
            }
            421 => {
                if !pick_color(h, &mut s.bg) {
                    return;
                }
            }
            _ => {}
        }
        with(h, |v| {
            let p = v.n.page_mut().unwrap();
            if let Node::Cell { look, .. } = p.form.root.leaf(p.selected) {
                let l = look.get_or_insert_with(Look::default);
                match id {
                    419 => {
                        l.font = Some(Face {
                            name: s.face,
                            size: s.size,
                            bold: s.bold,
                            italic: s.italic,
                        })
                    }
                    420 => l.ink = Some(format!("#{:06X}", s.ink)),
                    421 => l.fill = Some(format!("#{:06X}", s.bg)),
                    _ => *look = None,
                }
            }
        });
        render(h);
        dirty();
        return;
    }
    if id == 406 {
        let Some(path) = dialog(h, false, true, true) else {
            return;
        };
        let bytes = with(h, |v| {
            v.n.page()
                .map(|p| serde_json::to_vec_pretty(&p.form).unwrap())
        });
        if let Some(data) = bytes {
            if storage::publish(&path, &data).is_err() {
                warn("版式导出失败")
            }
        }
        return;
    }
    if (400..=404).contains(&id) {
        let original = plain_text(h);
        let first_use = with(h, |v| select_builtin(&mut v.n, id, &original));
        if first_use && !with(h, |v| v.n.fold) {
            fit_first_use(h, id);
        }
    } else if id == 405 {
        let Some(path) = dialog(h, false, false, true) else {
            return;
        };
        let Some(mut p) = fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= 32768)
            .and_then(|_| fs::read(path).ok())
            .and_then(|b| Page::parse(&b))
        else {
            warn("无效的 .leaflayout 版式。请检查版本、分区数、标题和分隔比例。");
            return;
        };
        let original = plain_text(h);
        let ok = with(h, |v| {
            if v.n
                .pages
                .iter()
                .filter(|p| !["四方格", "康奈尔", "看板", "周计划"].contains(&p.name()))
                .count()
                >= 12
            {
                return false;
            }
            let base = p.form.name.chars().take(27).collect::<String>();
            for j in 2..=18 {
                if !v.n.pages.iter().any(|a| a.name() == p.name())
                    && !(["四方格", "康奈尔", "看板", "周计划"].contains(&p.name()))
                {
                    break;
                }
                p.form.name = format!("{base} {j}");
            }
            p.texts[0] = original;
            v.n.pages.push(p);
            v.n.active = v.n.pages.len();
            true
        });
        if !ok {
            warn("这张便签已导入 12 个版式，请在新便签导入。");
            return;
        }
    } else if id == 410 || id == 411 {
        begin(h, id == 410, false);
        return;
    } else {
        let ok = with(h, |v| {
            if (430..446).contains(&id) {
                let i = (id - 430) as usize;
                if i < v.n.pages.len() {
                    v.n.active = i + 1
                }
                return true;
            }
            let Some(p) = v.n.page_mut() else {
                return false;
            };
            match id {
                412 | 413 => return p.divide(if id == 412 { Axis::X } else { Axis::Y }),
                414 => return p.combine(),
                415..=418 => {
                    if let Node::Cell { kind, .. } = p.form.root.leaf(p.selected) {
                        *kind = [Kind::Text, Kind::Markdown, Kind::Todo, Kind::Board]
                            [(id - 415) as usize]
                    }
                }
                _ => return false,
            }
            true
        });
        if !ok {
            warn(if id == 414 {
                "只能合并同一分隔线两侧的相邻末级分区。"
            } else {
                "最多 12 个分区，嵌套不能超过 6 层。"
            });
            return;
        }
    }
    with(h, |v| {
        v.panels = State::default();
        v.scroll = 0;
        v.soft_start = 0;
    });
    render(h);
    dirty();
}

pub fn focus(h: HWND, x: i32, y: i32) {
    with(h, |v| {
        if let Some(i) = v.panels.hit(x, y).and_then(index) {
            if let Some(p) = v.n.page_mut() {
                p.selected = i
            }
        }
    })
}
fn toggle(t: &mut String, line: usize) {
    let Some((i, l)) = rows(t).into_iter().find(|(i, _)| *i == line) else {
        return;
    };
    let pos = t.split_inclusive('\n').take(i).map(str::len).sum::<usize>();
    let new = format!("{}{}", if checked(l) { "☐ " } else { "☑ " }, body(l));
    t.replace_range(pos..pos + l.len(), &new);
}
pub unsafe fn click_cell(h: HWND, x: i32, y: i32) {
    let Some(hit) = with(h, |v| v.panels.hit(x, y)) else {
        return;
    };
    focus(h, x, y);
    match hit {
        Hit::Text(i, target) => {
            let anchor = with(h, |v| {
                v.panels
                    .targets
                    .get(target)?
                    .resolve(&v.n.page()?.texts[i], x)
            });
            begin(h, false, false);
            if let Some(anchor) = anchor {
                anchor.place(with(h, |v| v.edit), None);
            }
            return;
        }
        Hit::Body(_) | Hit::Title(_) | Hit::Append(_) => {
            begin(
                h,
                matches!(hit, Hit::Title(_)),
                matches!(hit, Hit::Append(_)),
            );
            return;
        }
        _ => with(h, |v| {
            let p = v.n.page_mut().unwrap();
            match hit {
                Hit::Tab(i) => p.selected = i,
                Hit::Toggle(i, l) => toggle(&mut p.texts[i], l),
                Hit::Mark(i, k) => {
                    let t = &mut p.texts[i];
                    if let Some(c @ ("x" | "X" | " ")) = t.get(k..k + 1) {
                        t.replace_range(k..k + 1, if c == " " { "x" } else { " " })
                    }
                }
                Hit::Move(i, l, j) => {
                    p.transfer(i, l, j);
                    v.panels.scroll[j] = rows(&p.texts[j]).len().saturating_sub(1);
                }
                _ => {}
            }
        }),
    }
    render(h);
    dirty();
}
pub unsafe fn mouse(h: HWND, msg: u32, x: i32, y: i32) -> bool {
    if with(h, |v| v.n.page().is_none() || v.editing || v.n.fold) {
        return false;
    }
    let (hover, drag) = with(h, |v| (v.panels.hit(x, y), v.panels.drag));
    match msg {
        WM_LBUTTONDBLCLK if matches!(hover, Some(Hit::Divider(..))) => {
            if let Some(Hit::Divider(_, tag, ..)) = hover {
                with(h, |v| v.n.page_mut().unwrap().form.root.adjust(tag, 50))
            }
            render(h);
            dirty();
            true
        }
        WM_LBUTTONDOWN if matches!(hover, Some(Hit::Divider(..) | Hit::Card(..))) => {
            with(h, |v| v.panels.drag = hover);
            SetCapture(h);
            true
        }
        WM_MOUSEMOVE => {
            if let Some(hit) = drag.or(hover) {
                match hit {
                    Hit::Divider(axis, tag, start, len) => {
                        SetCursor(LoadCursorW(
                            nil(),
                            if axis == Axis::X {
                                IDC_SIZEWE
                            } else {
                                IDC_SIZENS
                            },
                        ));
                        if drag.is_some() {
                            let pos = if axis == Axis::X { x } else { y };
                            let r = ((pos - start) * 100 / len.max(1)).clamp(10, 90) as u8;
                            with(h, |v| v.n.page_mut().unwrap().form.root.adjust(tag, r));
                            render(h);
                            dirty();
                        }
                        return true;
                    }
                    Hit::Card(i, _) => {
                        SetCursor(LoadCursorW(nil(), IDC_HAND));
                        if drag.is_some() {
                            let changed = with(h, |v| {
                                let j = hover.and_then(index).filter(|j| {
                                    *j != i
                                        && v.n.page().unwrap().form.root.cell(*j).1 == Kind::Board
                                });
                                std::mem::replace(&mut v.panels.target, j) != j
                            });
                            if changed {
                                render(h)
                            }
                        }
                        return true;
                    }
                    _ => {}
                }
            }
            false
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if drag.is_some() => {
            with(h, |v| {
                v.panels.drag = None;
                v.panels.target = None;
            });
            if msg == WM_LBUTTONUP {
                ReleaseCapture();
                if let Some(Hit::Card(i, l)) = drag {
                    if let Some(j) = hover.and_then(index) {
                        if j == i {
                            focus(h, x, y);
                            let anchor = with(h, |v| {
                                let text = &v.n.page().unwrap().texts[i];
                                let (_, raw) = rows(text).into_iter().find(|(n, _)| *n == l)?;
                                input::Target::item(RECT::default(), text, raw).resolve(text, 0)
                            });
                            begin(h, false, false);
                            if let Some(anchor) = anchor {
                                anchor.place(with(h, |v| v.edit), None);
                            }
                            return true;
                        }
                        with(h, |v| {
                            let p = v.n.page_mut().unwrap();
                            p.transfer(i, l, j);
                            v.panels.scroll[j] = rows(&p.texts[j]).len().saturating_sub(1);
                        });
                    }
                }
            }
            render(h);
            dirty();
            true
        }
        _ => false,
    }
}
pub unsafe fn wheel(h: HWND, l: isize, up: bool) -> bool {
    let mut pt = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    ScreenToClient(h, &mut pt);
    with(h, |v| {
        let Some(p) = v.n.page() else { return false };
        let i = v
            .panels
            .hit(pt.x, pt.y)
            .and_then(index)
            .unwrap_or(p.selected);
        let s = &mut v.panels.scroll[i];
        *s = if up {
            s.saturating_sub(1)
        } else {
            s.saturating_add(1)
        };
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_editor_preserves_line_endings() {
        for (original, live, expected) in [
            ("甲\n乙\r\n", "甲\r\n乙\r\n", "甲\n乙\r\n"),
            ("甲\n乙", "甲\r\n丙", "甲\r\n丙"),
            ("甲\n", "甲", "甲"),
            ("甲", "甲\r\n", "甲\r\n"),
            ("", "\r\n", "\r\n"),
            ("甲\n乙", "甲\r\n\r\n乙", "甲\r\n\r\n乙"),
        ] {
            assert_eq!(preserve_breaks(original, live.into()), expected);
        }
    }
    #[test]
    fn layouts_are_content_free() {
        for (i, src) in BUILTINS.iter().enumerate() {
            let mut p = Page::parse(src.as_bytes()).unwrap();
            assert_eq!(p.texts.len(), [4, 3, 3, 7][i]);
            p.texts[0] = "私人笔记".to_owned();
            let template = serde_json::to_vec_pretty(&p.form).unwrap();
            assert!(!String::from_utf8_lossy(&template).contains("私人笔记"));
            assert!(Page::parse(&template)
                .unwrap()
                .texts
                .iter()
                .all(String::is_empty));
            let restored: Page = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
            assert_eq!(restored.texts, p.texts);
        }
    }
    #[test]
    fn split_merge_preserves_text() {
        let mut p = Page::parse(BUILTINS[1].as_bytes()).unwrap();
        p.selected = 1;
        p.texts[1] = "原文".into();
        p.texts[2] = "总结".into();
        assert!(p.divide(Axis::X));
        p.texts[2] = "新文".into();
        assert!(p.combine());
        assert_eq!(p.texts, ["", "原文\r\n新文", "总结"]);
        assert!(p.valid());
        p.selected = 2;
        assert!(!p.combine());
    }
    #[test]
    fn nested_ratio_targets_only_chosen_branch() {
        let mut p = Page::parse(BUILTINS[0].as_bytes()).unwrap();
        p.form.root.adjust(3, 63);
        let tree = serde_json::to_value(&p.form.root).unwrap();
        assert_eq!(tree["second"]["ratio"], 63);
        assert_eq!(tree["first"]["ratio"], 50);
    }
    #[test]
    fn board_moves_one_row() {
        let mut p = Page::parse(BUILTINS[2].as_bytes()).unwrap();
        p.texts[0] = "一\r\n\r\n二\r\n三".into();
        p.transfer(0, 2, 1);
        assert_eq!(p.texts, ["一\r\n\r\n三", "二", ""]);
        p.transfer(1, 0, 2);
        assert_eq!(p.texts[2], "二");
    }
    #[test]
    fn invalid_forms_rejected() {
        let template = BUILTINS[1];
        for invalid in [
            template.replace("\"version\": 1", "\"version\": 9"),
            template.replace("\"axis\": \"x\"", "\"axis\": \"z\""),
            template.replace("\"ratio\": 30", "\"ratio\": 0"),
            template.replace("\"kind\": \"text\"", "\"kind\": \"text\", \"body\": \"x\""),
        ] {
            assert!(Page::parse(invalid.as_bytes()).is_none());
        }
        assert!(Page::parse(&vec![b' '; 32769]).is_none());
        let mut p = Page::parse(template.as_bytes()).unwrap();
        for _ in 0..20 {
            p.divide(Axis::Y);
        }
        assert!(p.valid() && p.texts.len() <= 12);
    }
}
