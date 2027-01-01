pub mod editor;
pub(crate) mod files;
pub(crate) mod frame;
mod layers;
mod markdown;
pub(crate) mod panels;
mod studio;
mod surface;
pub use studio::*;
const AUTO: u32 = 0x1000000;
fn tint(c: u32, fallback: u32) -> u32 {
    if c >= AUTO {
        fallback
    } else {
        c
    }
}
fn header_mark(
    s: &Style,
    left: i32,
    bar: i32,
    accent: u32,
    mut pixel: impl FnMut(i32, i32, u32, u32),
) {
    if s.decoration == 1 {
        for x in left..left + px(3) {
            for y in bar / 2 - px(8)..bar / 2 + px(8) {
                pixel(x, y, accent, 255);
            }
        }
    }
    if s.decoration == 0 {
        let rad = px(6);
        for y in -rad..rad {
            for x in -rad..rad {
                let cov = surface::shape_alpha(x, y, rad, rad);
                pixel(
                    left + rad + x,
                    bar / 2 + y,
                    accent,
                    (255. * cov + 0.5) as u32,
                );
            }
        }
    }
}
fn note_accent(s: &Style) -> u32 {
    let accent = match s.kind {
        1 => 0xffcf72,
        2 | 4 => 0x83efd2,
        3 => 0x745bb0,
        7 => 0x925b29,
        _ => match s.bg {
            0xd7f2db | 0xdcf2d8 => 0x36865b,
            0xdaebff => 0x568acc,
            _ => 0xe29b20,
        },
    };
    tint(s.accent, accent)
}
pub fn header(h: HWND) -> i32 {
    px(with(h, |v| v.n.style.as_ref().unwrap().bar))
}
struct Region {
    target: i32,
    i: i32,
    j: i32,
    w: i32,
    h: i32,
    ink: u32,
    fill: u32,
    radius: i32,
    card: bool,
}
impl Region {
    fn new(i: i32, j: i32, w: i32, h: i32, ink: u32, fill: u32) -> Self {
        Self {
            i,
            j,
            w,
            h,
            ink,
            fill,
            target: 0,
            radius: 0,
            card: false,
        }
    }
}
fn glyph_coverage(a: u32) -> u32 {
    // Fractional coverage correction preserves the core and transparent pixels.
    if a > 0 && a < 255 {
        a + ((a * (255 - a) * 3) >> 12)
    } else {
        a
    }
}
fn shades(
    p: &mut [u32],
    w: i32,
    ht: i32,
    regions: &[Region],
    ink: u32,
    bg: &[u32],
    shadow: bool,
    photo: Option<&PhotoDeltas>,
) {
    // The low byte contains antialiasing coverage until the final composite.
    for a in p.iter_mut() {
        *a = (*a & 255) | (ink << 8);
    }
    let mut under = if regions.iter().any(|r| r.fill < AUTO) {
        if let Some(photo) = photo {
            let mut expanded: Vec<_> = photo.reversed().collect();
            expanded.reverse();
            expanded
        } else if bg.len() == 1 {
            vec![bg[0]; p.len()]
        } else {
            bg.to_vec()
        }
    } else {
        vec![]
    };
    for r in regions {
        let x = r.i.max(0);
        let end = (r.i + r.w).min(w);
        if x >= end {
            continue;
        }
        for y in r.j.max(0)..(r.j + r.h).min(ht) {
            for k in (y * w + x) as usize..(y * w + end) as usize {
                if r.ink < AUTO {
                    p[k] = (p[k] & 255) | (r.ink << 8);
                }
                if r.fill < AUTO && under[k] >> 24 > 0 {
                    let rad = r.radius.min(r.w / 2).min(r.h / 2);
                    let opacity = if rad > 0 {
                        let u = k as i32 % w - r.i;
                        let v = y - r.j;
                        surface::region_alpha(u, v, r.w, r.h, rad, r.card)
                    } else if r.j == 0 {
                        180
                    } else {
                        90
                    };
                    under[k] = composite(under[k], r.fill, opacity);
                }
            }
        }
    }
    let count = p.len();
    let mut finish = |i: usize, mut b| {
        if shadow && i > w as usize {
            b = composite(b, 0, (p[i - w as usize - 1] & 255) * 2 / 3);
        }
        let a = p[i] & 255;
        let a = glyph_coverage(a);
        p[i] = composite(b, p[i] >> 8, a);
    };
    if let (true, Some(photo)) = (under.is_empty(), photo) {
        // Decode directly into the final reverse-order composite.
        for (i, pixel) in (0..count).rev().zip(photo.reversed()) {
            finish(i, pixel);
        }
    } else {
        let base = if under.is_empty() { bg } else { &under };
        for i in (0..count).rev() {
            finish(i, if base.len() == 1 { base[0] } else { base[i] });
        }
    }
}
pub fn reversed(h: HWND) -> bool {
    with(h, |v| v.n.style.as_ref().unwrap().reverse)
}

use super::*;
use std::cell::OnceCell;
use windows_sys::Win32::{
    Graphics::GdiPlus as gp,
    UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*},
};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    layout: u8,
    shape: u8,
    fastener: u8,
    sticker: u8,
    cover: String,
    cover_height: i32,
    sticker_file: String,
    sticker_angle: i32,
    sticker_size: i32,
    sticker_x: i32,
    sticker_y: i32,
    sticker_alpha: u8,
    pub bar: i32,
    decoration: u8,
    align: u8,
    divider: bool,
    bar_bg: u32,
    title_ink: u32,
    tool_ink: u32,
    accent: u32,
    gap: i32,
    paragraph: i32,
    heading_size: [i32; 6],
    heading_color: [u32; 6],
    heading_bold: [bool; 6],
    strong: u32,
    em: u32,
    highlight: u32,
    quote: u32,
    quote_bg: u32,
    code: u32,
    code_bg: u32,
    code_face: String,
    code_radius: i32,
    quote_line: u32,
    check_shape: u8,
    check_color: u32,
    done_ink: u32,
    done_strike: bool,
    progress: u8,
    progress_color: u32,
    progress_width: i32,
    reverse: bool,
    kind: u8,
    pub bg: u32,
    end: u32,
    ink: u32,
    pub opacity: u8,
    veil: u8,
    angle: u16,
    fit: u8,
    image: String,
    face: String,
    italic: bool,
    title_face: String,
    pub(super) title_size: i32,
    title_bold: bool,
    title_italic: bool,
    bold: bool,
    shadow: bool,
    pub(crate) depth: u8,
    edge: u8,
    line: u32,
    radius: i32,
    pad: i32,
    tools: u8,
    pub size: i32,
    density: u8,
}
impl Default for Style {
    fn default() -> Self {
        Self::paper()
    }
}
impl Style {
    pub fn paper() -> Self {
        Self {
            density: 1,
            layout: 0,
            shape: 0,
            fastener: 0,
            sticker: 0,
            cover: String::new(),
            cover_height: 98,
            sticker_file: String::new(),
            sticker_angle: 0,
            sticker_size: 94,
            sticker_x: 96,
            sticker_y: 94,
            sticker_alpha: 88,
            bar: 36,
            decoration: 0,
            align: 0,
            divider: false,
            bar_bg: AUTO,
            title_ink: AUTO,
            tool_ink: AUTO,
            accent: AUTO,
            gap: 10,
            paragraph: 0,
            heading_size: [0; 6],
            heading_color: [AUTO; 6],
            heading_bold: [true; 6],
            strong: AUTO,
            em: AUTO,
            highlight: 0xffdb72,
            quote: AUTO,
            quote_bg: AUTO,
            code: AUTO,
            code_bg: AUTO,
            code_face: "Consolas".into(),
            code_radius: 4,
            quote_line: AUTO,
            check_shape: 0,
            check_color: AUTO,
            done_ink: AUTO,
            done_strike: true,
            progress: 1,
            progress_color: AUTO,
            progress_width: 3,
            reverse: false,
            kind: 0,
            bg: 0xfff3c4,
            end: 0xc5e5fa,
            ink: 0x272d34,
            opacity: 100,
            veil: 20,
            angle: 45,
            fit: 0,
            image: String::new(),
            face: "Microsoft YaHei UI".into(),
            bold: false,
            italic: false,
            title_face: String::new(),
            title_size: 16,
            title_bold: true,
            title_italic: false,
            shadow: false,
            depth: 0,
            edge: 0,
            line: 0xffffff,
            radius: 12,
            pad: 16,
            tools: 1,
            size: 16,
        }
    }
    pub fn sanitize(&mut self) {
        self.size = self.size.clamp(12, 36);
        self.title_size = self.title_size.clamp(11, 24);
        self.title_face = self.title_face.chars().take(31).collect();
        self.code_radius = self.code_radius.clamp(0, 14);
        self.bar = self.bar.clamp(32, 56);
        self.gap = self.gap.clamp(0, 28);
        self.paragraph = self.paragraph.clamp(0, 28);
        self.progress_width = self.progress_width.clamp(1, 8);
        self.code_face = self.code_face.chars().take(31).collect();
        for a in &mut self.heading_size {
            *a = (*a).clamp(0, 48);
        }
        self.pad = self.pad.clamp(6, 32);
        self.radius = self.radius.clamp(0, 40);
        self.opacity = self.opacity.min(100);
        self.veil = self.veil.min(100);
        self.edge = self.edge.min(4);
        self.density = self.density.min(2);
        self.kind = self.kind.min(7);
        self.layout = self.layout.min(4);
        self.shape = self.shape.min(3);
        self.fastener = self.fastener.min(2);
        self.sticker = self.sticker.min(3);
        self.cover_height = self.cover_height.clamp(36, 360);
        self.sticker_angle = self.sticker_angle.clamp(0, 359);
        self.sticker_size = self.sticker_size.clamp(16, 320);
        self.sticker_x = self.sticker_x.clamp(0, 100);
        self.sticker_y = self.sticker_y.clamp(0, 100);
        self.sticker_alpha = self.sticker_alpha.min(100);
        self.angle %= 360;
        self.fit %= 4;
        self.tools %= 3;
        self.depth = self.depth.min(2);
        self.face = self.face.chars().take(31).collect();
    }
}
pub fn rgb(x: u32) -> u32 {
    (x & 255) << 16 | (x & 0xff00) | ((x >> 16) & 255)
}
fn style(h: HWND) -> Style {
    with(h, |v| v.n.style.as_ref().unwrap().clone())
}
fn load(p: PathBuf) -> Option<Style> {
    let mut s: Style = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
    s.sanitize();
    Some(s)
}
pub fn default_style() -> Option<Style> {
    load(path().with_file_name("default.json"))
}
pub unsafe fn typeface(s: &Style, size: i32, title: bool, strike: bool) -> HFONT {
    CreateFontW(
        -px(size),
        0,
        0,
        0,
        if if title { s.title_bold } else { s.bold } {
            700
        } else {
            400
        },
        if title { s.title_italic } else { s.italic } as u32,
        0,
        strike as u32,
        1,
        0,
        0,
        4,
        0,
        wide(if title && !s.title_face.is_empty() {
            &s.title_face
        } else {
            &s.face
        })
        .as_ptr(),
    )
}
unsafe fn sub(m: HMENU, label: &str) -> HMENU {
    let a = CreatePopupMenu();
    AppendMenuW(m, MF_POPUP, a as usize, wide(label).as_ptr());
    a
}
unsafe fn row(m: HMENU, id: usize, label: &str, on: bool) {
    AppendMenuW(m, if on { MF_CHECKED } else { 0 }, id, wide(label).as_ptr());
}
unsafe fn group(m: HMENU, name: &str, start: usize, labels: &[&str], current: usize) {
    let a = sub(m, name);
    for (i, l) in labels.iter().enumerate() {
        row(a, start + i, l, i == current);
    }
}
pub unsafe fn options(h: HWND, m: HMENU) {
    let s = style(h);
    if with(h, |v| v.failed) {
        row(m, 34, "背景加载失败 · 重选图片…", false);
    }
    row(m, 38, "待办清单 · 每行一项", with(h, |v| v.n.todo));
    row(m, 140, "Markdown\tCtrl+M", with(h, |v| v.n.markdown));
    row(m, 47, "修改标题…\tF2", false);
    row(m, 141, "标题字体与字号…", false);
    row(m, 43, "正文字体与字号…\tCtrl+D", false);
    let enabled = with(h, |v| v.n.smooth_edit);
    let available = editor::smooth_available(&s);
    if available || enabled {
        row(
            m,
            143,
            if available {
                "编辑时使用 Noto Sans SC Medium"
            } else {
                "编辑字体不可用 · 已跟随正文"
            },
            enabled,
        );
    } else {
        AppendMenuW(
            m,
            MF_STRING | MF_GRAYED,
            143,
            w!("编辑字体 · 未安装 Noto Sans SC Medium"),
        );
    }
    row(m, 39, "编辑正文", false);
    group(
        m,
        "主题",
        30,
        &[
            "极简纸笺",
            "透明文字",
            "透光玻璃",
            "渐变",
            "图片…",
            "横线纸",
            "方格纸",
            "牛皮纸",
        ],
        s.kind as usize,
    );
    let a = sub(m, "背景与色彩");
    for (i, l) in ["麦芽黄", "薄荷绿", "晴空蓝", "樱花粉", "浅藤紫", "雾白"]
        .iter()
        .enumerate()
    {
        row(a, 10 + i, l, s.bg == rgb(COLORS[i]));
    }
    row(a, 48, "输入 HEX 底色…", false);
    row(a, 40, "自选底色 / 渐变起点…", false);
    row(a, 41, "渐变终点…", false);
    group(
        a,
        "渐变方向",
        50,
        &["水平", "右下", "竖直", "左下"],
        s.angle as usize / 45,
    );
    row(a, 34, "选择背景图片…", false);
    group(
        a,
        "图片适配",
        54,
        &["填充", "适应", "拉伸", "平铺"],
        s.fit as usize,
    );
    for (label, id, value) in [
        ("背景不透明度", 60, s.opacity),
        ("图片底色遮罩", 81, s.veil),
    ] {
        let b = sub(a, &format!("{}  {}%", label, value));
        for i in 0..=20 {
            row(b, id + i, &format!("{}%", i * 5), value as usize == i * 5);
        }
    }
    let b = sub(m, "文字与窗口");
    row(b, 42, "文字颜色…", false);
    row(b, 142, "标题恢复默认字体", false);
    row(b, 23, "放大文字", false);
    row(b, 24, "缩小文字", false);
    row(b, 44, "粗体", s.bold);
    row(b, 45, "文字阴影", s.shadow);
    group(
        b,
        "圆角",
        110,
        &["直角", "小", "中", "大"],
        [0, 6, 12, 22]
            .iter()
            .position(|x| *x == s.radius)
            .unwrap_or(9),
    );
    group(b, "边框", 114, &["无", "细", "中", "粗"], s.edge as usize);
    row(b, 46, "边框颜色…", false);
    group(
        b,
        "内边距",
        118,
        &["紧凑", "标准", "宽松"],
        [10, 16, 24].iter().position(|x| *x == s.pad).unwrap_or(9),
    );
    group(
        b,
        "工具栏",
        121,
        &["常驻", "悬浮显示", "隐藏"],
        s.tools as usize,
    );
    group(
        b,
        "窗口阴影",
        124,
        &["关闭", "柔和", "明显"],
        s.depth as usize,
    );
    let c = sub(m, "我的主题");
    for (id, name) in [
        (130, "设为新便签默认样式"),
        (131, "应用默认样式"),
        (132, "复制外观"),
        (133, "粘贴外观"),
        (134, "导出主题…"),
        (135, "导入主题…"),
    ] {
        row(c, id, name, false);
    }
}
thread_local! {static COPY:RefCell<Option<Style>>=const{RefCell::new(None)};static GP:OnceCell<usize>=const{OnceCell::new()};}
unsafe fn file(h: HWND, image: bool, save: bool) -> Option<PathBuf> {
    dialog(h, image, save, false)
}
unsafe fn dialog(h: HWND, image: bool, save: bool, template: bool) -> Option<PathBuf> {
    let filter = if template {
        w!("轻笺版式\0*.leaflayout\0")
    } else if image {
        w!("图片\0*.jpg;*.jpeg;*.png;*.bmp\0")
    } else {
        w!("轻笺主题\0*.json\0")
    };
    pick_file(
        h,
        save,
        filter,
        true,
        if template {
            w!("leaflayout")
        } else {
            w!("json")
        },
    )
}
pub(super) unsafe fn pick_file(
    h: HWND,
    save: bool,
    filter: *const u16,
    allow_replace: bool,
    extension: *const u16,
) -> Option<PathBuf> {
    let mut d: OPENFILENAMEW = zeroed();
    let mut name = [0u16; 4096];
    d.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    d.hwndOwner = h;
    d.lpstrFile = name.as_mut_ptr();
    d.nMaxFile = name.len() as u32;
    d.lpstrFilter = filter;
    d.lpstrDefExt = extension;
    d.Flags = OFN_EXPLORER
        | OFN_NOCHANGEDIR
        | OFN_PATHMUSTEXIST
        | if save {
            if allow_replace {
                OFN_OVERWRITEPROMPT
            } else {
                0
            }
        } else {
            OFN_FILEMUSTEXIST
        };
    if (if save {
        GetSaveFileNameW(&mut d)
    } else {
        GetOpenFileNameW(&mut d)
    }) == 0
    {
        return None;
    }
    Some(String::from_utf16_lossy(&name[..name.iter().position(|x| *x == 0)?]).into())
}
pub unsafe fn preview(h: HWND, id: i32) {
    if matches!(id,10..=15|30..=33|35..=37|50..=101|110..=126) {
        apply(h, id, true);
    } else if with(h, |v| v.preview.take().is_some()) {
        render(h);
    }
}
unsafe fn pick_color(h: HWND, x: &mut u32) -> bool {
    let mut palette = [0u32; 16];
    let mut c: CHOOSECOLORW = zeroed();
    c.lStructSize = size_of::<CHOOSECOLORW>() as u32;
    c.hwndOwner = h;
    c.lpCustColors = palette.as_mut_ptr();
    c.Flags = CC_FULLOPEN | CC_RGBINIT;
    c.rgbResult = rgb(*x);
    if ChooseColorW(&mut c) == 0 {
        return false;
    }
    *x = rgb(c.rgbResult);
    true
}
unsafe fn pick_font(h: HWND, s: &mut Style, title: bool) -> bool {
    let face = if title && !s.title_face.is_empty() {
        &s.title_face
    } else {
        &s.face
    };
    let mut l: LOGFONTW = zeroed();
    l.lfHeight = -px(if title { s.title_size } else { s.size });
    l.lfItalic = if title { s.title_italic } else { s.italic } as u8;
    l.lfWeight = if if title { s.title_bold } else { s.bold } {
        700
    } else {
        400
    };
    for (a, b) in l.lfFaceName.iter_mut().take(31).zip(face.encode_utf16()) {
        *a = b;
    }
    let mut c: CHOOSEFONTW = zeroed();
    c.lStructSize = size_of::<CHOOSEFONTW>() as u32;
    c.hwndOwner = h;
    c.lpLogFont = &mut l;
    c.Flags = CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_NOVERTFONTS;
    if ChooseFontW(&mut c) == 0 {
        return false;
    }
    let new_face = String::from_utf16_lossy(&l.lfFaceName)
        .trim_end_matches('\0')
        .into();
    if title {
        s.title_face = new_face;
        s.title_size = (-l.lfHeight * 96 / DPI.get()).clamp(11, 24);
        s.title_bold = l.lfWeight >= 600;
        s.title_italic = l.lfItalic != 0;
    } else {
        s.face = new_face;
        s.italic = l.lfItalic != 0;
        s.size = (-l.lfHeight * 96 / DPI.get()).clamp(12, 36);
        s.bold = l.lfWeight >= 600;
    }
    true
}
pub unsafe fn change(h: HWND, id: i32) {
    apply(h, id, false);
}
unsafe fn apply(h: HWND, id: i32, preview: bool) {
    let mut s = style(h);
    match id {
        140 => with(h, |v| {
            v.n.markdown = !v.n.markdown;
            if v.n.markdown {
                v.n.todo = false;
            }
        }),
        143 => {
            with(h, |v| v.n.smooth_edit = !v.n.smooth_edit);
        }
        142 => {
            s.title_face.clear();
            s.title_bold = true;
            s.title_italic = false;
            s.title_size = 16;
        }
        47 => {
            editor::title_start(h);
            return;
        }
        161..=163 => with(h, |v| {
            v.n.todo = id == 163;
            v.n.markdown = id == 162;
        }),
        170..=174 => {
            s.kind = 0;
            s.bg = editor::QUICK[(id - 170) as usize];
            s.opacity = 100;
            s.ink = editor::ink(s.bg);
            s.shadow = false;
            s.title_ink = AUTO;
            s.bar_bg = AUTO;
            s.tool_ink = AUTO;
            s.accent = AUTO;
            if id == 174 {
                s = serde_json::from_str(include_str!("theme/night.json")).expect("bundled theme");
            }
        }
        48 => {
            let Some(code) = prompt(h, "底色 · #RRGGBB", &format!("#{:06X}", s.bg)) else {
                return;
            };
            let hex = code.trim().trim_start_matches('#');
            match u32::from_str_radix(hex, 16) {
                Ok(c) if hex.len() == 6 => s.bg = c,
                _ => {
                    warn("请输入六位十六进制颜色。");
                    return;
                }
            }
        }
        10..=15 => {
            s.bg = rgb(COLORS[(id - 10) as usize]);
            s.ink = 0x272d34;
            if s.kind == 1 || s.kind == 2 {
                s.kind = 0;
                s.opacity = 100;
            }
        }
        20..=22 => s.opacity = [100, 85, 70][(id - 20) as usize],
        23 | 24 => s.size = (s.size + if id == 23 { 2 } else { -2 }).clamp(12, 36),
        30..=37 => {
            let mut base = s.clone();
            let reset = Style::paper();
            base.image.clear();
            base.bg = reset.bg;
            base.ink = reset.ink;
            base.opacity = 100;
            base.shadow = false;
            base.edge = 0;
            base.size = s.size;
            base.face = s.face.clone();
            base.bold = s.bold;
            base.italic = s.italic;
            base.title_face = s.title_face.clone();
            base.title_size = s.title_size;
            base.title_bold = s.title_bold;
            base.title_italic = s.title_italic;
            base.kind = (id - 30) as u8;
            match id {
                31 => {
                    base.opacity = 0;
                    base.ink = 0xffffff;
                    base.shadow = true;
                }
                32 => {
                    base.bg = 0x173c49;
                    base.ink = 0xf6ffff;
                    base.opacity = 76;
                    base.edge = 1;
                    base.line = 0x85acb6;
                }
                33 => {
                    base.bg = 0xffe3de;
                    base.end = 0xc8e2ff;
                }
                34 => {
                    let Some(p) = file(h, true, false) else {
                        return;
                    };
                    let Some(img) = picture(&p.to_string_lossy()) else {
                        warn("无法加载此图片。");
                        return;
                    };
                    gp::GdipDisposeImage(img);
                    base.image = p.to_string_lossy().into();
                    base.ink = 0xffffff;
                    base.bg = 0x0a1927;
                    base.veil = 45;
                    base.shadow = true;
                }
                35 | 36 => base.bg = 0xfffcf2,
                37 => base.bg = 0xe0be8a,
                _ => {}
            }
            s = base;
        }
        38 => with(h, |v| {
            v.n.todo = !v.n.todo;
            if v.n.todo {
                v.n.markdown = false;
            }
        }),
        39 => {
            if panels::active(h) {
                panels::choose(h, 411);
                return;
            }
            edit(h, true);
            return;
        }
        40..=42 | 46 => {
            let x = match id {
                40 => &mut s.bg,
                41 => &mut s.end,
                42 => &mut s.ink,
                _ => &mut s.line,
            };
            if !pick_color(h, x) {
                return;
            }
        }
        43 | 141 => {
            let title = id == 141;
            if !pick_font(h, &mut s, title) {
                return;
            }
        }
        124..=126 => s.depth = (id - 124) as u8,
        44 => s.bold = !s.bold,
        45 => s.shadow = !s.shadow,
        50..=53 => s.angle = ((id - 50) * 45) as u16,
        54..=57 => s.fit = (id - 54) as u8,
        60..=80 => s.opacity = ((id - 60) * 5) as u8,
        81..=101 => s.veil = ((id - 81) * 5) as u8,
        110..=113 => s.radius = [0, 6, 12, 22][(id - 110) as usize],
        114..=117 => s.edge = (id - 114) as u8,
        118..=120 => s.pad = [10, 16, 24][(id - 118) as usize],
        121..=123 => s.tools = (id - 121) as u8,
        130 | 134 => {
            let p = if id == 130 {
                path().with_file_name("default.json")
            } else {
                let Some(p) = file(h, false, true) else {
                    return;
                };
                p
            };
            if p == path() || storage::publish(&p, &serde_json::to_vec_pretty(&s).unwrap()).is_err()
            {
                warn("无法写入主题。");
            }
            return;
        }
        132 => {
            COPY.set(Some(s));
            return;
        }
        131 | 133 | 135 => {
            let t = match id {
                131 => default_style(),
                133 => COPY.with_borrow(Clone::clone),
                _ => {
                    let Some(p) = file(h, false, false) else {
                        return;
                    };
                    load(p)
                }
            };
            let Some(t) = t else {
                warn("暂无可用主题。");
                return;
            };
            s = t;
        }
        _ => return,
    }
    if preview {
        with(h, |v| v.preview = Some(s));
        render(h);
        return;
    }
    install(h, s);
}
unsafe fn install(h: HWND, s: Style) {
    let f = editor::editor_font(&s, with(h, |v| v.n.smooth_edit));
    let (e, old) = with(h, |v| {
        v.n.font = s.size;
        v.n.style = Some(s);
        v.scroll = 0;
        v.soft_start = 0;
        (v.edit, std::mem::replace(&mut v.font, f))
    });
    SendMessageW(e, WM_SETFONT, f as usize, 1);
    DeleteObject(old);
    editor::sync_editor(h);
    render(h);
    dirty();
}

unsafe fn gdiplus_ready() -> bool {
    GP.with(|c| {
        *c.get_or_init(|| {
            let mut startup: gp::GdiplusStartupInput = zeroed();
            startup.GdiplusVersion = 1;
            let mut t = 0;
            gp::GdiplusStartup(&mut t, &startup, nil());
            t
        })
    }) != 0
}

unsafe fn picture(p: &str) -> Option<*mut gp::GpImage> {
    if !matches!(p.as_bytes(), [_, b':', b'\\' | b'/', ..]) {
        return None;
    }
    if !gdiplus_ready() {
        return None;
    }
    let mut img = nil();
    if gp::GdipLoadImageFromFile(wide(p).as_ptr(), &mut img) == 0 {
        Some(img)
    } else {
        None
    }
}
// The source is flattened once per drag. Never share temporary frames with other notes.
pub(crate) struct ResizeImage {
    path: String,
    bg: u32,
    pixels: Vec<u32>,
    width: usize,
    height: usize,
}
fn sample_axis(pos: i32, span: i32, count: usize) -> (usize, usize, u32) {
    let fixed = (((2 * pos as i64 + 1) * count as i64 * 128 / span as i64) - 128)
        .clamp(0, ((count - 1) * 256) as i64);
    let i = fixed as usize >> 8;
    (i, (i + 1).min(count - 1), fixed as u32 & 255)
}
fn lerp(a: u32, b: u32, t: u32) -> u32 {
    let channels = |mask| (((a & mask) * (256 - t) + (b & mask) * t) >> 8) & mask;
    channels(0xff00ff) | channels(0xff00)
}
impl ResizeImage {
    fn paint(&self, p: &mut [u32], w: i32, h: i32, fit: u8) {
        let sx = w as f64 / self.width as f64;
        let sy = h as f64 / self.height as f64;
        let k = if fit == 0 { sx.max(sy) } else { sx.min(sy) };
        let (tw, th) = if fit == 2 {
            (w, h)
        } else {
            (
                ((self.width as f64 * k).round() as i32).max(1),
                ((self.height as f64 * k).round() as i32).max(1),
            )
        };
        let (x, y) = ((w - tw) / 2, (h - th) / 2);
        let x0 = x.max(0);
        let cols: Vec<_> = (x0..(x + tw).min(w))
            .map(|i| sample_axis(i - x, tw, self.width))
            .collect();
        for j in y.max(0)..(y + th).min(h) {
            let (a, b, t) = sample_axis(j - y, th, self.height);
            let line = |r: usize| &self.pixels[r * self.width..(r + 1) * self.width];
            let (top, bottom) = (line(a), line(b));
            for (dst, &(l, r, u)) in p[(j * w + x0) as usize..].iter_mut().zip(&cols) {
                *dst = lerp(lerp(top[l], top[r], u), lerp(bottom[l], bottom[r], u), t);
            }
        }
    }
}
#[test]
fn preview_bilinear_channels_and_bounds() {
    for t in 0..256 {
        assert_eq!(lerp(0xffffff, 0xffffff, t), 0xffffff);
        assert_eq!(
            lerp(0xff0000, 0x00ffff, t),
            ((255 * (256 - t) / 256) << 16) | (255 * t / 256) * 257
        );
    }
    assert_eq!(sample_axis(0, 512, 1), (0, 0, 0));
    assert_eq!(sample_axis(511, 512, 2), (1, 1, 0));
}
#[test]
fn preview_fit_modes_preserve_letterbox() {
    let source = ResizeImage {
        path: String::new(),
        bg: 0,
        pixels: vec![0xff0000, 0x0000ff],
        width: 2,
        height: 1,
    };
    for fit in 0..3 {
        let mut frame = [0xabcdef; 16];
        source.paint(&mut frame, 4, 4, fit);
        assert_eq!(frame[0] == 0xabcdef, fit == 1);
        assert_eq!(frame[15] == 0xabcdef, fit == 1);
        assert!(frame[4] >> 16 > frame[7] >> 16);
    }
}
unsafe fn resize_preview(h: HWND, p: &mut [u32], s: &Style, w: i32, ht: i32) -> bool {
    if h.is_null() || s.fit == 3 || !with(h, |v| v.resizing) {
        return false;
    }
    if !with(h, |v| {
        v.source
            .as_ref()
            .is_some_and(|img| img.path == s.image && img.bg == s.bg)
    }) {
        let Some((mut pixels, width, height)) =
            layers::raster(&s.image, 1024, 1024, false, 0, true)
        else {
            return false;
        };
        for c in &mut pixels {
            *c = mix(s.bg, *c, *c >> 24);
        }
        with(h, |v| {
            v.source = Some(ResizeImage {
                path: s.image.clone(),
                bg: s.bg,
                pixels,
                width: width as usize,
                height: height as usize,
            })
        });
    }
    with(h, |v| v.source.as_ref().unwrap().paint(p, w, ht, s.fit));
    true
}
unsafe fn draw_picture(dc: HDC, s: &Style, w: i32, h: i32) -> bool {
    let Some(img) = picture(&s.image) else {
        return false;
    };
    let mut g = nil();
    let (mut x, mut y) = (0, 0);
    gp::GdipGetImageWidth(img, &mut x);
    gp::GdipGetImageHeight(img, &mut y);
    let mut ok = false;
    if x > 0 && y > 0 && gp::GdipCreateFromHDC(dc, &mut g) == 0 {
        let (a, b) = (w as f64 / x as f64, h as f64 / y as f64);
        let k = if s.fit == 0 { a.max(b) } else { a.min(b) };
        let (mut tw, mut th) = ((x as f64 * k).round() as i32, (y as f64 * k).round() as i32);
        if s.fit == 2 {
            tw = w;
            th = h;
        }
        if s.fit == 3 {
            tw = (x as i32).max(16);
            th = (y as i32).max(16);
            for j in (0..h).step_by(th as usize) {
                for i in (0..w).step_by(tw as usize) {
                    ok = gp::GdipDrawImageRectI(g, img, i, j, tw, th) == 0;
                }
            }
        } else {
            ok = gp::GdipDrawImageRectI(g, img, (w - tw) / 2, (h - th) / 2, tw, th) == 0;
        }
        gp::GdipDeleteGraphics(g);
    }
    gp::GdipDisposeImage(img);
    ok
}
pub(super) fn mix(a: u32, b: u32, t: u32) -> u32 {
    let ch = |k: u32| ((((a >> k) & 255) * (255 - t) + ((b >> k) & 255) * t) / 255) << k;
    ch(0) | ch(8) | ch(16)
}
// Rule the writable area after line breaking. A single oversized step emits
// just one baseline for a wrapped or variable-height Markdown row.
fn paper_rules(
    regions: &mut Vec<Region>,
    s: &Style,
    left: i32,
    right: i32,
    start: i32,
    bottom: i32,
    step: i32,
) {
    let mut y = start + step.max(1) - 1;
    while y < bottom {
        regions.push(Region::new(
            left,
            y,
            right - left,
            1,
            AUTO,
            mix(s.bg, s.ink, 58),
        ));
        y += step.max(1);
    }
}
unsafe fn background(hwnd: HWND, dc: HDC, p: &mut [u32], s: &Style, w: i32, h: i32) -> bool {
    let opacity = (s.opacity as u32 * 255 / 100).max(1);
    // Solid and transparent sheets have one premultiplied color.
    if matches!(s.kind, 0 | 1) {
        p.fill((opacity << 24) | mix(0, s.bg, opacity));
        return true;
    }
    if s.kind == 4 {
        p.fill(s.bg);
    }
    let image = s.kind == 4 && (resize_preview(hwnd, p, s, w, h) || draw_picture(dc, s, w, h));
    GdiFlush();
    let gradient = surface::Gradient::new(w, h, s.angle);
    let line = px(s.size + s.gap + s.paragraph + 2).max(1);
    let bar = px(s.bar);
    let mut seed = 271u32;
    for (y, row) in p.chunks_exact_mut(w as usize).enumerate() {
        let y = y as i32;
        let top = (h - y) * 255 / h;
        for (x, c) in row.iter_mut().enumerate() {
            let x = x as i32;
            let mut a = opacity;
            let color = match s.kind {
                2 => {
                    // Diagonal light on the upper left fades towards the opposite corner.
                    let light = (top * 2 + (w - x) * 255 / w) / 3;
                    let sheen = light * light / 255;
                    a += (255 - opacity) * sheen as u32 / 700;
                    let tint = mix(s.bg, 0x647d9b, ((255 - light) / 14) as u32);
                    mix(tint, 0xffffff, (sheen / 6) as u32)
                }
                3 => mix(s.bg, s.end, gradient.at(x, y)),
                4 if image => mix(*c, s.bg, s.veil as u32 * 255 / 100),
                5..=7 => {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let amount = if s.kind == 7 { seed >> 28 } else { seed >> 30 };
                    let paper = mix(s.bg, if seed & 256 == 0 { 0 } else { 0xffffff }, amount);
                    if s.kind == 6 && y > bar && ((y - bar) % line == 0 || x % line == 0) {
                        mix(paper, s.ink, 16)
                    } else {
                        paper
                    }
                }
                _ => s.bg,
            };
            *c = (a << 24) | mix(0, color, a);
        }
    }
    s.kind != 4 || image
}
// GDI grayscale glyph coverage is composited separately from the wallpaper.
fn composite(back: u32, ink: u32, coverage: u32) -> u32 {
    if coverage == 0 {
        return back;
    }
    let a = coverage + ((back >> 24) * (255 - coverage) / 255);
    (a << 24) | mix(back, ink, coverage)
}
unsafe fn label(dc: HDC, text: &str, x: i32, y: i32, right: i32, height: i32, flags: u32) {
    let mut r = RECT {
        left: x,
        top: y,
        right,
        bottom: y + height,
    };
    DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
}
fn checked(line: &str) -> bool {
    line.starts_with("☑ ")
}
fn body(line: &str) -> &str {
    line.strip_prefix("☑ ")
        .or_else(|| line.strip_prefix("☐ "))
        .unwrap_or(line)
}
fn rows(t: &str) -> Vec<(usize, &str)> {
    t.split('\n')
        .enumerate()
        .map(|(i, l)| (i, l.trim_end_matches('\r')))
        .filter(|(_, l)| !l.trim().is_empty())
        .collect()
}
pub unsafe fn click(h: HWND, x: i32, y: i32) {
    let (e, todo, scroll, fold) = with(h, |v| (v.edit, v.n.todo, v.scroll, v.n.fold));
    if fold {
        return;
    }
    let s = style(h);
    let mut t = contents(e);
    if with(h, |v| v.n.markdown) {
        if let Some(offset) = with(h, |v| {
            v.hits
                .iter()
                .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                .map(|hit| hit.1)
        }) {
            if let Some(mark @ (" " | "X" | "x")) = t.get(offset..offset + 1) {
                let replacement = if mark == " " { "x" } else { " " };
                // RichEdit counts CRLF as one character and astral characters as two.
                let pos = t[..offset]
                    .encode_utf16()
                    .filter(|&unit| unit != 13)
                    .count();
                SendMessageW(e, 0xb1, pos, (pos + 1) as isize);
                SendMessageW(e, 0xc2, 1, wide(replacement).as_ptr() as isize);
                render(h);
                dirty();
                return;
            }
        }
    }

    let start = px(s.bar + 8) + layers::extra(&s, rect(h).bottom);
    if todo
        && x < px(s.pad + 26)
        && y >= start
        && y < rect(h).bottom - px(if s.progress == 0 { 4 } else { 32 })
    {
        let index = scroll + ((y - start) / px(s.size + s.gap + 2)) as usize;
        if let Some(&(i, line)) = rows(&t).get(index) {
            let pos = t.split_inclusive('\n').take(i).map(str::len).sum::<usize>();
            let new = format!("{}{}", if checked(line) { "☐ " } else { "☑ " }, body(line));
            t.replace_range(pos..pos + line.len(), &new);
            SendMessageW(e, 0xb1, 0, -1);
            SendMessageW(e, 0xc2, 0, wide(&t).as_ptr() as isize);
            render(h);
            dirty();
            return;
        }
    }
    let anchor = with(h, |v| {
        v.targets
            .iter()
            .rev()
            .find(|hit| {
                let r = hit.area;
                y >= r.top && y < r.bottom && x >= r.left && x < r.right
            })
            .and_then(|hit| hit.resolve(&t, x))
    });
    edit(h, true);
    if let Some(anchor) = anchor {
        let first = with(h, |v| {
            v.targets.first().and_then(|target| target.resolve(&t, 0))
        });
        anchor.place(e, first);
    } else if !todo && !with(h, |v| v.n.markdown) {
        input::place(
            e,
            x - px(s.pad),
            y - start,
            &t,
            scroll,
            s.kind == 5 || s.gap != 10 || s.paragraph != 0,
            with(h, |v| v.soft_start),
        );
    }
}
pub unsafe fn edit(h: HWND, on: bool) {
    if !with(h, |v| v.title_edit.is_null()) {
        editor::title_end(h, true);
        if !on {
            return;
        }
    }
    if on {
        editor::refresh_brush(h);
    }
    let (e, was, fold) = with(h, |v| (v.edit, v.editing, v.n.fold));
    if was == on || on && fold {
        return;
    }
    if !on && files::editing(h) && !files::finish_edit(h) {
        return;
    }
    with(h, |v| {
        v.editing = on;
        v.markdown_preview = None;
        v.hot_tool = None;
        v.pressed_tool = None;
    });
    if on {
        editor::begin_input(h);
        layout(h);
        InvalidateRect(h, null(), 1);
        SetFocus(e);
    } else {
        if GetCapture() == h {
            ReleaseCapture();
        }
        if !files::active(h)
            && !panels::active(h)
            && with(h, |v| v.n.todo)
            && IsWindowVisible(e) != 0
        {
            let (first, _) = input::first_row(e, false);
            let row = contents(e)
                .lines()
                .take(first)
                .filter(|line| !line.trim().is_empty())
                .count();
            with(h, |v| v.scroll = row);
        }
        if !files::active(h)
            && !panels::active(h)
            && !with(h, |v| v.n.markdown || v.n.todo)
            && IsWindowVisible(e) != 0
        {
            let s = style(h);
            let (first, soft) = input::first_row(e, s.kind == 5 || s.gap != 10 || s.paragraph != 0);
            with(h, |v| {
                v.scroll = first;
                v.soft_start = soft;
            });
        }
        ShowWindow(e, SW_HIDE);
        panels::finish(h);
        frame::clear(h);
        editor::reading_corners(h);
        // Reset redirected painting before UpdateLayeredWindow can resume.
        editor::clear_layer(h);
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32,
        );
        render(h);
    }
}
pub unsafe fn hover(h: HWND, nc: bool) {
    let mut tr: TRACKMOUSEEVENT = zeroed();
    tr.cbSize = size_of::<TRACKMOUSEEVENT>() as u32;
    tr.hwndTrack = h;
    tr.dwFlags = TME_LEAVE | if nc { TME_NONCLIENT } else { 0 };
    TrackMouseEvent(&mut tr);
    if !with(h, |v| std::mem::replace(&mut v.hover, true)) && style(h).tools == 1 {
        render(h);
    }
}
pub unsafe fn leave(h: HWND) {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    ScreenToClient(h, &mut p);
    if PtInRect(&rect(h), p) == 0
        && with(h, |v| std::mem::replace(&mut v.hover, false))
        && style(h).tools == 1
    {
        render(h);
    }
}
// Distance to two round-ended segments, sampled at the physical pixel centre.
fn check_alpha(x: i32, y: i32, r: i32) -> u32 {
    let r = r as f32;
    let dx = x as f32 + 0.5 + 0.16 * r;
    let dy = y as f32 + 0.5 - 0.34 * r;
    let t = ((dx.abs() - dy) * 0.5).clamp(0., if dx < 0. { 0.38 * r } else { 0.72 * r });
    let distance = ((dx.abs() - t).powi(2) + (dy + t).powi(2)).sqrt();
    ((0.12 * r + 0.5 - distance).clamp(0., 1.) * 255.) as u32
}
pub unsafe fn render(h: HWND) {
    if !with(h, |v| v.hidden) {
        draw_note(h, None);
    }
}
pub(crate) unsafe fn draw_note(h: HWND, sample: Option<(usize, &mut [u8])>) {
    draw_note_inner(h, sample, false);
}
pub(crate) unsafe fn restore_backdrop(h: HWND) {
    let editing = with(h, |v| v.editing);
    if !editing {
        render(h);
    } else if matches!(style(h).layout, 2 | 3) && !panels::active(h) {
        draw_note_inner(h, None, true);
    }
}
unsafe fn draw_note_inner(h: HWND, sample: Option<(usize, &mut [u8])>, backdrop_only: bool) {
    let demo = sample.as_ref().map_or(0, |v| v.0);
    let (e, editing, hover, top, fold, todo, scroll) = with(h, |v| {
        (
            v.edit, v.editing, v.hover, v.n.top, v.n.fold, v.n.todo, v.scroll,
        )
    });
    if editing && demo == 0 && !backdrop_only {
        return;
    }
    let r = rect(h);
    let (w, ht) = if cfg!(feature = "creator") && demo == 3 {
        (px(520).min(1200), px(360).min(1230))
    } else if demo == 3 && panels::active(h) {
        (
            r.right.clamp(px(220).min(1200), 1200),
            r.bottom.clamp(px(120).min(1400), 1400),
        )
    } else if demo > 0 {
        (px(326).min(1200), px(338).min(1400))
    } else {
        (r.right, r.bottom)
    };
    let fold = demo == 0 && fold;
    let linked = demo == 0 && files::active(h);
    let todo = !linked && (demo == 5 || demo < 4 && todo);
    let scroll = if demo == 0 { scroll } else { 0 };
    if w <= 0 || ht <= 0 || w as i64 * ht as i64 > 20000000 {
        return;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -ht;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let dc = CreateCompatibleDC(nil());
    let mut bits = nil();
    let bm = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, nil(), 0);
    if bits.is_null() {
        DeleteDC(dc);
        return;
    }
    let old = SelectObject(dc, bm);
    let p = std::slice::from_raw_parts_mut(bits as *mut u32, (w * ht) as usize);
    let mut s = with(h, |v| v.preview.clone()).unwrap_or_else(|| style(h));
    let divided = !linked && demo < 4 && panels::active(h);
    if linked && matches!(s.layout, 2..=4) {
        s.layout = 0;
    }
    if divided && !fold {
        panels::adapt(h, &mut s, w, ht);
    }
    if demo == 0 && (s.layout == 4 || panels::active(h)) {
        let mut now: SYSTEMTIME = zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now);
        let elapsed = now.wHour as u32 * 3600 + now.wMinute as u32 * 60 + now.wSecond as u32;
        SetTimer(h, 72, (86401 - elapsed) * 1000, None);
    }
    let (ok, cache) = backdrop(h, dc, p, &s, w, ht);
    if backdrop_only {
        SelectObject(dc, old);
        DeleteObject(bm);
        DeleteDC(dc);
        return;
    }

    let mask = mask_surface(w, ht);
    if let Some((surface, _, _)) = mask {
        SelectObject(dc, surface);
        mask_scale(dc);
    } else {
        // Direct GDI fallback needs a cleared surface. resolve_mask clears its own rows.
        p.fill(0);
    }
    SetBkMode(dc, 1);
    SetTextColor(dc, 0xffffff);
    let head = typeface(&s, s.title_size, true, false);
    let normal = typeface(&s, s.size, false, false);
    let strike = typeface(&s, s.size, false, true);
    let orig = SelectObject(dc, head);
    let cached = linked.then(|| files::text(h));
    let local;
    let t = if let Some(text) = cached.as_ref() {
        text.as_ref()
    } else {
        local=match demo{_ if divided=>String::new(),6=>"# 一级标题\n## 二级标题\n### 三级标题\n#### 四级标题\n##### 五级标题\n###### 六级标题".into(),4=>"## 实验记录\n用 **粗体** 标出 *关键* 内容\n> 保持好奇，记录发现\n行内代码 \x60let x = 1\x60 和 ==高亮==\n### 待验证\n- [ ] 对比两组实验数据".to_owned(),5=>"整理参考资料\n☑ 校对图表\n对比两组实验参数\n☑ 归档数据".to_owned(),_=>contents(e)};
        local.as_str()
    };
    let items = if linked { vec![] } else { rows(t) };
    let left = px(s.pad);
    let tools = s.tools == 0 || s.tools == 1 && (hover || demo != 0);
    let mut regions = vec![];
    let bar = px(s.bar);
    let extra = if linked {
        px(files::STRIP)
    } else {
        layers::extra(&s, ht)
    };
    let start = px(s.bar + 8) + extra;
    let split = w - px(if tools { 112 } else { 16 });
    regions.push(Region::new(0, 0, w, bar, s.title_ink, s.bar_bg));
    if tools {
        regions.push(Region::new(
            split,
            0,
            w - split,
            bar,
            tint(s.tool_ink, s.ink),
            AUTO,
        ));
    }
    let single = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
    let md =
        linked || !divided && (demo == 6 || demo == 4 || demo < 4 && with(h, |v| v.n.markdown));
    let mut custom = if linked {
        files::title(h)
    } else {
        with(h, |v| v.n.title.clone())
    };
    if divided {
        custom = panels::caption(h).unwrap()
    }
    if demo >= 4 {
        custom = if demo == 4 || demo == 6 {
            "灵感速记"
        } else {
            "今日计划"
        }
        .into();
    }
    let auto = md && custom.is_empty() && markdown::heading(&t).is_some();
    if auto {
        custom = markdown::plain(markdown::heading(&t).unwrap());
    } else if md && !linked {
        custom = markdown::plain(custom.trim_start_matches("# "));
    }

    let title = if !custom.is_empty() {
        &custom
    } else if fold {
        items.first().map(|x| body(x.1)).unwrap_or("轻笺")
    } else if todo {
        "待办清单"
    } else {
        "轻笺"
    };
    label(
        dc,
        title,
        left + if s.decoration == 2 { 0 } else { px(17) },
        0,
        w - px(if tools { 112 } else { 16 }),
        bar,
        single
            | match s.align {
                1 => DT_CENTER,
                2 => DT_RIGHT,
                _ => 0,
            },
    );
    if tools {
        let f = editor::glyph(17);
        SelectObject(dc, f);
        let pin = if top { "\u{e77a}" } else { "\u{e718}" };
        for (text, start, end) in if s.reverse {
            [(pin, 76, 39), ("\u{e710}", 112, 76), ("\u{e712}", 39, 4)]
        } else {
            [(pin, 112, 76), ("\u{e710}", 76, 39), ("\u{e712}", 39, 4)]
        } {
            label(
                dc,
                text,
                w - px(start),
                0,
                w - px(end),
                bar,
                single | DT_CENTER,
            );
        }
        SelectObject(dc, normal);
        DeleteObject(f);
    }
    SelectObject(dc, normal);
    if linked {
        if !fold {
            files::draw(h, dc, &s, w, bar, Some(&mut regions));
        }
    } else {
        layers::date(dc, &s, left, w, extra, &mut regions);
    }
    let line = px(s.size + s.gap + 2);
    let mut progress = None;
    let mut boxes = Vec::new();
    let mut targets = if demo == 0 {
        with(h, |v| std::mem::take(&mut v.targets))
    } else {
        vec![]
    };
    targets.clear();
    let mut cell_boxes = vec![];
    let mut dots = vec![];
    if !fold {
        if divided {
            panels::draw(
                h,
                dc,
                &s,
                w,
                ht,
                bar + extra,
                &mut regions,
                &mut cell_boxes,
                &mut dots,
                normal,
                strike,
                demo == 0,
            );
        } else if !linked && items.is_empty() {
            if s.kind == 5 {
                paper_rules(&mut regions, &s, left, w - left, start, ht - px(10), line);
            }
            label(
                dc,
                if todo {
                    "点击添加待办"
                } else if md {
                    "点击写 Markdown"
                } else {
                    "点击输入正文"
                },
                left,
                start,
                w - left,
                line,
                single,
            );
        } else if todo {
            if s.kind == 5 {
                paper_rules(
                    &mut regions,
                    &s,
                    left,
                    w - left,
                    start,
                    ht - px(if s.progress == 0 { 4 } else { 32 }),
                    line,
                );
            }
            let count = items.len();
            let done = items.iter().filter(|x| checked(x.1)).count();
            let visible =
                ((ht - start - px(if s.progress == 0 { 4 } else { 32 })) / line).max(1) as usize;
            let first = scroll.min(count.saturating_sub(visible));
            with(h, |v| v.scroll = first);
            for (j, (_, l)) in items.iter().skip(first).take(visible).enumerate() {
                let y = start + j as i32 * line;
                let yes = checked(l);
                SelectObject(dc, normal);
                boxes.push((left, y + line / 2, yes));
                if yes {
                    regions.push(Region::new(left, y, w - left, line, s.done_ink, AUTO));
                }
                SelectObject(dc, if yes && s.done_strike { strike } else { normal });
                targets.push(input::Target::item(
                    RECT {
                        left: left + px(26),
                        top: y,
                        right: w - left,
                        bottom: y + line,
                    },
                    &t,
                    body(l),
                ));
                label(dc, body(l), left + px(26), y, w - left, line, single);
            }
            if s.progress != 0 {
                let small = font(12);
                SelectObject(dc, small);
                label(
                    dc,
                    &format!("已完成 {done} / {count}"),
                    left,
                    ht - px(33),
                    left + px(100),
                    px(24),
                    single,
                );
                SelectObject(dc, normal);
                DeleteObject(small);
                if s.progress == 1 {
                    progress = Some((done, count));
                }
            }
        } else {
            if s.kind == 5 || md || s.gap != 10 || s.paragraph != 0 {
                markdown::draw(
                    h,
                    dc,
                    &s,
                    &t,
                    auto,
                    left,
                    w - left,
                    ht - px(10),
                    start,
                    scroll,
                    &mut regions,
                    md,
                    &mut boxes,
                    &mut targets,
                    None,
                );
            } else {
                let first = if scroll == 0 {
                    0
                } else {
                    scroll.min(t.matches('\n').count())
                };
                let soft = if demo == 0 {
                    with(h, |v| {
                        v.scroll = first;
                        v.soft_start
                    })
                } else {
                    0
                };
                let from = input::paragraph_start(&t, first, soft);
                label(
                    dc,
                    &t[from..],
                    left,
                    start,
                    w - left,
                    ht - start - px(10),
                    DT_WORDBREAK | DT_EDITCONTROL,
                );
            }
        }
    }
    if demo == 0 {
        with(h, |v| v.targets = targets);
    }
    SelectObject(dc, orig);
    for f in [head, normal, strike] {
        DeleteObject(f);
    }
    GdiFlush();
    if let Some((surface, bits, pitch)) = mask {
        SetMapMode(dc, MM_TEXT);
        SelectObject(dc, bm);
        let data = std::slice::from_raw_parts(bits, pitch * ht as usize * 4);
        resolve_mask(data, pitch, w as usize, p);
        DeleteObject(surface);
    }
    let mut bg = std::borrow::Cow::Borrowed(cache.pixels.as_slice());
    if let Some(sticker) = &cache.sticker {
        sticker.protect(bg.to_mut(), p, w as usize);
    }
    shades(
        p,
        w,
        ht,
        &regions,
        s.ink,
        &bg,
        s.shadow,
        cache.photo.as_ref(),
    );
    let accent = note_accent(&s);
    let mut pixel = |x: i32, y: i32, color: u32, a: u32| {
        if x >= 0 && x < w && y >= 0 && y < ht {
            let c = &mut p[(y * w + x) as usize];
            *c = composite(*c, color, a);
        }
    };
    if s.divider {
        for x in left..w - left {
            pixel(x, bar - 1, tint(s.title_ink, s.ink), 65);
        }
    }
    if linked && !fold {
        files::lines(h, w, bar, &s, |r, c, a| {
            for y in r.top..r.bottom {
                for x in r.left..r.right {
                    pixel(x, y, c, a);
                }
            }
        });
    }
    header_mark(&s, left, bar, accent, &mut pixel);
    for (cx, cy, color) in dots {
        let radius = px(5);
        for dy in -radius..radius {
            for dx in -radius..radius {
                let alpha = surface::shape_alpha(dx, dy, radius, radius);
                pixel(cx + dx, cy + dy, color, (alpha * 255. + 0.5) as u32);
            }
        }
    }
    let half = px(8);
    for (left, cy, yes) in boxes.into_iter().chain(cell_boxes) {
        let corner = match s.check_shape {
            1 => half,
            2 => 0,
            _ => px(3),
        };
        let stroke = (px(3) + 1) / 2;
        for y in -half..half {
            for x in -half..half {
                let outer = surface::shape_alpha(x, y, half, corner);
                let a = if yes {
                    outer
                } else {
                    outer - surface::shape_alpha(x, y, half - stroke, corner - stroke)
                };
                if a > 0. {
                    pixel(
                        left + half + x,
                        cy + y,
                        if yes {
                            tint(s.check_color, accent)
                        } else {
                            tint(s.check_color, s.ink)
                        },
                        (a.min(1.) * 235.) as u32,
                    );
                }
                if yes {
                    let alpha = check_alpha(x, y, half);
                    if alpha > 0 {
                        pixel(
                            left + half + x,
                            cy + y,
                            editor::ink(tint(s.check_color, accent)),
                            alpha,
                        );
                    }
                }
            }
        }
    }
    if let Some((done, count)) = progress {
        let start = left + px(100);
        let inset = if s.shape == 2 { left.max(px(34)) } else { left };
        let length = (w - inset - start).max(0);
        let top = ht - px(20 + s.progress_width);
        let height = ht - px(20) - top;
        for y in top..ht - px(20) {
            for x in 0..length {
                let alpha = surface::region_alpha(
                    x,
                    y - top,
                    length,
                    height,
                    (height / 2).min(length / 2),
                    false,
                );
                let filled = (x as usize) * count < (length as usize) * done;
                pixel(
                    start + x,
                    y,
                    if filled {
                        tint(s.progress_color, accent)
                    } else {
                        s.ink
                    },
                    (if filled { 255 } else { 48 }) * alpha / 90,
                );
            }
        }
    }
    surface::finish(p, w, ht, &s);
    if let Some((_, data)) = sample {
        let bytes = std::slice::from_raw_parts(p.as_ptr().cast::<u8>(), p.len() * 4);
        data[..4].copy_from_slice(&w.to_le_bytes());
        data[4..8].copy_from_slice(&ht.to_le_bytes());
        data[8..12].copy_from_slice(&(ok as i32).to_le_bytes());
        data[12..12 + bytes.len()].copy_from_slice(bytes);
        // Compact hit map after the bitmap, in preview pixel coordinates.
        let mut at = 16 + bytes.len();
        let mut targets = vec![
            (2, 0, 0, split, bar),
            (if tools { 7 } else { 2 }, split, 0, w - split, bar),
            (if todo { 6 } else { 3 }, 0, bar, w, ht - bar),
        ];
        targets.extend(
            regions
                .iter()
                .filter(|a| a.target > 0)
                .map(|a| (a.target, a.i, a.j, a.w, a.h)),
        );
        if extra > 0 {
            targets.push((9, 0, bar, w, extra));
        }
        if let Some((x, y, sw, sh)) = cache.sticker.as_ref().map(|s| s.rect) {
            targets.push((10, x, y, sw, sh));
        }
        let count = targets.len().min(512);
        data[at - 4..at].copy_from_slice(&(count as i32).to_le_bytes());
        for (id, x, y, width, height) in targets.into_iter().take(count) {
            for field in [id, x, y, width, height] {
                data[at..at + 4].copy_from_slice(&field.to_le_bytes());
                at += 4;
            }
        }

        SelectObject(dc, old);
        DeleteObject(bm);
        DeleteDC(dc);
        return;
    }
    let blend = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1,
    };
    let result = UpdateLayeredWindow(
        h,
        nil(),
        null(),
        &SIZE { cx: w, cy: ht },
        dc,
        &POINT { x: 0, y: 0 },
        0,
        &blend,
        ULW_ALPHA,
    );
    SelectObject(dc, old);
    DeleteObject(bm);
    DeleteDC(dc);
    with(h, |v| v.failed = !ok || result == 0);
}

// The backdrop excludes text and controls, which are composited separately.
#[derive(PartialEq, Eq)]
struct BackdropKey {
    size: (i32, i32),
    dpi: i32,
    paper: (u8, u32, u8),
    gradient: Option<(u32, u16)>,
    grid: Option<(i32, u32)>,
    image: Option<(String, u8, u8)>,
    cover_band: (i32, i32),
    cover: Option<(u8, String, u8)>,
    stripe: Option<u32>,
    shape: u8,
    fastener: (u8, u8),
    sticker: Option<(u8, String, i32, i32, i32, i32, u8)>,
}
impl BackdropKey {
    fn new(s: &Style, w: i32, ht: i32) -> Self {
        let cover_band = (px(s.bar), layers::extra(s, ht));
        Self {
            size: (w, ht),
            dpi: DPI.get(),
            paper: (s.kind, s.bg, s.opacity),
            gradient: (s.kind == 3).then_some((s.end, s.angle)),
            grid: (s.kind == 6).then_some((px(s.size + s.gap + s.paragraph + 2), s.ink)),
            image: (s.kind == 4).then(|| (s.image.clone(), s.fit, s.veil)),
            cover_band,
            cover: (matches!(s.layout, 2 | 3) && cover_band.1 > 0)
                .then(|| (s.layout, s.cover.clone(), s.depth)),
            stripe: (s.layout == 1).then(|| tint(s.accent, s.ink)),
            shape: s.shape,
            fastener: (s.fastener, if s.fastener == 1 { s.depth } else { 0 }),
            sticker: (s.sticker != 0).then(|| {
                (
                    s.sticker,
                    s.sticker_file.clone(),
                    s.sticker_angle,
                    s.sticker_size,
                    s.sticker_x,
                    s.sticker_y,
                    s.sticker_alpha,
                )
            }),
        }
    }
}

// A signed 5/6/5 RGB difference, never a quantized color. The reserved
// escape also covers alpha changes. Large color jumps stay verbatim.
struct PhotoDeltas {
    steps: Vec<u16>,
    literals: Vec<u32>,
}
impl PhotoDeltas {
    const BIAS: u32 = 0x102010;
    fn pack(pixels: &[u32]) -> Option<Self> {
        let mut steps = Vec::with_capacity(pixels.len());
        let mut literals = Vec::new();
        let mut last = 0;
        for &pixel in pixels.iter().rev() {
            let d = pixel.wrapping_sub(last).wrapping_add(Self::BIAS);
            last = pixel;
            if d & !0x1f3f1f == 0 && d != 0x1f3f1f {
                steps.push(((d & 31) | ((d & 0x3f00) >> 3) | ((d & 0x1f0000) >> 5)) as u16);
            } else {
                // Keep the original bitmap if compression would save less than 25%.
                if literals.len() >= pixels.len() / 4 {
                    return None;
                }
                steps.push(u16::MAX);
                literals.push(pixel);
            }
        }
        literals.shrink_to_fit();
        Some(Self { steps, literals })
    }
    fn reversed(&self) -> impl Iterator<Item = u32> + '_ {
        let mut literals = self.literals.iter();
        let mut last = 0u32;
        self.steps.iter().map(move |&step| {
            last = if step == u16::MAX {
                *literals.next().unwrap()
            } else {
                let x = step as u32;
                let d = (x & 31) | ((x & 0x7e0) << 3) | ((x & 0xf800) << 5);
                last.wrapping_add(d).wrapping_sub(Self::BIAS)
            };
            last
        })
    }
}

pub struct Picture {
    photo: Option<PhotoDeltas>,
    sticker: Option<layers::Sticker>,
    key: Option<BackdropKey>,
    size: (i32, i32),
    pixels: Vec<u32>,
    cover_band: (i32, i32),
}
pub type Shared = std::rc::Rc<Picture>;
unsafe fn backdrop(h: HWND, dc: HDC, p: &mut [u32], s: &Style, w: i32, ht: i32) -> (bool, Shared) {
    let (resizing, hidden) = with(h, |v| (v.resizing, v.hidden));
    let temporary = s.kind == 4 && s.fit != 3 && resizing;
    let cached = !hidden
        && !temporary
        && (s.kind == 4 || s.sticker != 0 || matches!(s.layout, 2 | 3) || s.shape != 0);
    let key = cached.then(|| BackdropKey::new(s, w, ht));
    if let Some(key) = &key {
        if let Some(found) = V.with_borrow(|v| {
            v.iter()
                .filter_map(|x| x.cache.as_ref())
                .find(|x| x.key.as_ref() == Some(key))
                .cloned()
        }) {
            with(h, |v| v.cache = Some(found.clone()));
            return (true, found);
        }
    }
    // Represent a flat sheet by one premultiplied pixel. There is no need
    // to fill and copy a full DIB before it becomes the text mask.
    if matches!(s.kind, 0 | 1) && s.layout == 0 && s.sticker == 0 && s.shape == 0 && s.fastener == 0
    {
        with(h, |v| v.cache = None);
        let alpha = (s.opacity as u32 * 255 / 100).max(1);
        return (
            true,
            std::rc::Rc::new(Picture {
                photo: None,
                key: None,
                sticker: None,
                size: (w, ht),
                cover_band: (0, 0),
                pixels: vec![(alpha << 24) | mix(0, s.bg, alpha)],
            }),
        );
    }
    let base_ok = background(h, dc, p, s, w, ht);
    let mut sticker = None;
    let ok = layers::decorate(&mut sticker, s, p, w, ht) && base_ok;
    let cover_band = (px(s.bar), layers::extra(s, ht));
    // The editor reads cover rows directly. Never pack those or live previews.
    let photo = if cached
        && ok
        && s.kind == 4
        && sticker.is_none()
        && cover_band.1 == 0
        && p.len() >= 65536
        && !with(h, |v| v.preview.is_some() || v.resizing)
    {
        PhotoDeltas::pack(p)
    } else {
        None
    };
    let result = std::rc::Rc::new(Picture {
        pixels: if photo.is_some() {
            Vec::new()
        } else {
            p.to_vec()
        },
        photo,
        sticker,
        key,
        size: (w, ht),
        cover_band,
    });
    with(h, |v| {
        v.cache = if cached && ok {
            Some(result.clone())
        } else {
            None
        }
    });
    (ok, result)
}
pub(super) unsafe fn prompt(h: HWND, title: &str, initial: &str) -> Option<String> {
    let inst = GetModuleHandleW(null());
    // A narrow or folded note can be smaller than this dialog. Keep both
    // the edit field and the confirmation button on the anchor monitor.
    let mut pt = POINT::default();
    let monitor = if h == HOST.get() {
        GetCursorPos(&mut pt);
        MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
    } else {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r);
        pt = POINT {
            x: r.left,
            y: r.top,
        };
        MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    };
    let _scale = display::on_monitor(monitor);
    let (width, height) = (px(318), px(131));
    let (x, y, width, height) = display::work_area(monitor)
        .map(|a| display::fit(a, pt.x, pt.y, width, height))
        .unwrap_or((pt.x, pt.y, width, height));
    let d = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS,
        wide(title).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        x,
        y,
        width,
        height,
        h,
        nil(),
        inst,
        null(),
    );
    if d.is_null() {
        return None;
    }
    let input = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        w!("EDIT"),
        wide(initial).as_ptr(),
        WS_VISIBLE | WS_CHILD | ES_AUTOHSCROLL as u32,
        px(12),
        px(12),
        px(288),
        px(31),
        d,
        nil(),
        inst,
        null(),
    );
    let button = CreateWindowExW(
        0,
        w!("BUTTON"),
        w!("确定"),
        WS_VISIBLE | WS_CHILD | BS_DEFPUSHBUTTON as u32,
        px(212),
        px(53),
        px(88),
        px(30),
        d,
        nil(),
        inst,
        null(),
    );
    let f = font(15);
    for a in [input, button] {
        SendMessageW(a, WM_SETFONT, f as usize, 1);
    }
    input::observe(input);
    SendMessageW(input, 0xc5, 64, 0);
    SendMessageW(input, 0xb1, 0, -1);
    EnableWindow(h, 0);
    ShowWindow(d, SW_SHOW);
    SetFocus(input);
    let mut msg: MSG = zeroed();
    let mut out = None;
    while IsWindow(d) != 0 {
        if GetMessageW(&mut msg, nil(), 0, 0) <= 0 {
            PostQuitMessage(0);
            break;
        }
        if msg.message == WM_KEYDOWN && input::composing(msg.hwnd) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            continue;
        }
        if msg.message == WM_KEYDOWN && msg.wParam == 27 {
            break;
        }
        if (msg.message == WM_KEYDOWN && msg.wParam == 13)
            || (msg.hwnd == button && msg.message == WM_LBUTTONUP)
        {
            out = Some(contents(input));
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    EnableWindow(h, 1);
    if IsWindow(d) != 0 {
        DestroyWindow(d);
    }
    DeleteObject(f);
    if IsWindowVisible(h) != 0 {
        SetForegroundWindow(h);
    }
    out
}
pub fn hidden(h: HWND) -> bool {
    with(h, |v| v.n.style.as_ref().unwrap().tools == 2)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_cache_preserves_every_step_and_falls_back_on_noise() {
        let mut pixels = Vec::new();
        for d in 0u32..=65535 {
            let biased = (d & 31) | ((d & 0x7e0) << 3) | ((d & 0xf800) << 5);
            let base: u32 = 0xff808080;
            pixels.extend([
                base,
                base.wrapping_add(biased).wrapping_sub(PhotoDeltas::BIAS),
            ]);
        }
        pixels.extend([0xff000000, 0xffffffff, 0x807f0100, 0]);
        let packed = PhotoDeltas::pack(&pixels).unwrap();
        assert!(packed.reversed().eq(pixels.iter().rev().copied()));
        let noise = [0xff000000, 0xffffffff].repeat(10000);
        assert!(PhotoDeltas::pack(&noise).is_none());
    }

    #[test]
    fn photo_cache_matches_raw_composite_with_highlights_and_shadows() {
        let pixels: Vec<_> = (0u32..1024)
            .map(|i| 0xff000000 | ((i % 256) * 0x010101))
            .collect();
        let photo = PhotoDeltas::pack(&pixels).unwrap();
        for fill in [AUTO, 0xffee99] {
            let regions = [Region::new(4, 6, 21, 11, 0x334455, fill)];
            for shadow in [false, true] {
                let mut raw: Vec<_> = (0..1024).map(|i| (i * 11) & 255).collect();
                let mut packed = raw.clone();
                shades(&mut raw, 32, 32, &regions, 0x995544, &pixels, shadow, None);
                shades(
                    &mut packed,
                    32,
                    32,
                    &regions,
                    0x995544,
                    &[],
                    shadow,
                    Some(&photo),
                );
                assert_eq!(raw, packed);
            }
        }
    }

    #[test]
    fn independent_alpha() {
        assert_eq!(composite(0x01000000, 0xfafafa, 255), 0xfffafafa);
        assert_eq!(composite(0x30123412, 0xffffff, 0), 0x30123412);
    }
    #[test]
    fn checklist() {
        let t = rows("hello\r\n\r\n☑ 论文\r\n");
        assert_eq!(t, [(0, "hello"), (2, "☑ 论文")]);
        assert!(checked(t[1].1));
        assert_eq!(body(t[1].1), "论文");
    }
    #[test]
    fn night_swatch_agrees_with_gallery() {
        let quick: Style = serde_json::from_str(include_str!("theme/night.json")).unwrap();
        let catalog: serde_json::Value =
            serde_json::from_str(include_str!("../gallery.json")).unwrap();
        assert_eq!(quick.bg, editor::QUICK[4]);
        assert_eq!(serde_json::to_value(quick).unwrap(), catalog["夜海"]);
    }
    #[test]
    fn old_data() {
        let n:Note=serde_json::from_str(r#"{"x":1,"y":1,"width":300,"height":200,"text":"原文","top":true,"fold":false,"color":1,"alpha":255,"font":14}"#).unwrap();
        assert!(n.style.is_none() && n.top && !n.todo);
    }
}
unsafe fn mask_scale(dc: HDC) {
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 1, 1, nil());
    SetViewportExtEx(dc, 4, 4, nil());
}
// Supersample glyphs in a temporary monochrome DIB. A 4x4 coverage
// grid costs two bytes per output pixel and needs no persistent cache.
unsafe fn mask_surface(w: i32, h: i32) -> Option<(HBITMAP, *mut u8, usize)> {
    if w as i64 * h as i64 > 5_000_000 {
        return None;
    }
    #[repr(C)]
    struct Mono {
        header: BITMAPINFOHEADER,
        palette: [u32; 2],
    }
    let info = Mono {
        header: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w * 4,
            biHeight: -h * 4,
            biPlanes: 1,
            biBitCount: 1,
            ..zeroed()
        },
        palette: [0, 0xffffff],
    };
    let mut bits = nil();
    let bm = CreateDIBSection(
        nil(),
        (&info as *const Mono).cast(),
        DIB_RGB_COLORS,
        &mut bits,
        nil(),
        0,
    );
    if bm.is_null() {
        return None;
    }
    let pitch = ((w as usize * 4 + 31) / 32) * 4;
    std::ptr::write_bytes(bits.cast::<u8>(), 0, pitch * h as usize * 4);
    Some((bm, bits.cast(), pitch))
}
// One subpixel of overlap per side. Weights sum to 24 on each axis.
// Reuse the existing 1-bit mask; no extra frame buffer or font scaling.
const TAPS: [u32; 6] = [1, 5, 6, 6, 5, 1];
const WEIGHTS: [u32; 64] = {
    let mut table = [0; 64];
    let mut i = 0;
    while i < 64 {
        let mut j = 0;
        while j < 6 {
            table[i] += ((i >> j) as u32 & 1) * TAPS[j];
            j += 1;
        }
        i += 1;
    }
    table
};

fn resolve_mask(data: &[u8], pitch: usize, width: usize, pixels: &mut [u32]) {
    let stride = width.div_ceil(2);
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        row.fill(0);
        // Include the filter halo above and below the output row.
        let start = (y * 4).saturating_sub(1) * pitch;
        let end = ((y * 4 + 5) * pitch).min(data.len());
        if start < end
            && data[start..end]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|v| *v == [0; 4])
            && pitch % 4 == 0
        {
            continue;
        }
        for (tap, weight) in TAPS.iter().enumerate() {
            let line = y * 4 + tap;
            if line == 0 || line > data.len() / pitch {
                continue;
            }
            let start = (line - 1) * pitch;
            let src = &data[start..start + stride];
            // Distribute boundary samples from nonempty bytes only.
            for (j, &byte) in src.iter().enumerate() {
                if byte == 0 {
                    continue;
                }
                let x = j * 2;
                row[x] += WEIGHTS[(byte >> 3) as usize] * weight;
                if x + 1 < width {
                    row[x + 1] += WEIGHTS[((byte & 31) << 1) as usize] * weight;
                }
                if x > 0 && byte & 128 != 0 {
                    row[x - 1] += weight;
                }
                if x + 2 < width && byte & 1 != 0 {
                    row[x + 2] += weight;
                }
            }
        }
        for value in row {
            *value = (*value * 255 + 288) / 576;
        }
    }
}

#[test]
fn empty_mask_rows_clear_old_pixels_and_keep_neighbor_coverage() {
    let mut data = [0u8; 4 * 4 * 5];
    let mut pixels = [u32::MAX; 5 * 5];
    data[8 * 4] = 0xff;
    resolve_mask(&data, 4, 5, &mut pixels);
    assert_eq!(&pixels[..5], &[0; 5]);
    assert!(pixels[5] > 0 && pixels[10] > pixels[5]);
    assert_eq!(&pixels[15..], &[0; 10]);
}
#[test]
fn flat_sheet_matches_premultiplied_color() {
    let mut style = Style::paper();
    style.bg = 0x4c97da;
    for kind in [0, 1] {
        style.kind = kind;
        for opacity in [0, 1, 35, 82, 100] {
            style.opacity = opacity;
            let mut pixels = [u32::MAX; 15];
            assert!(unsafe { background(nil(), nil(), &mut pixels, &style, 5, 3) });
            let a = (opacity as u32 * 255 / 100).max(1);
            let expected = (a << 24) | mix(0, style.bg, a);
            assert_eq!(pixels, [expected; 15]);
            assert_eq!(composite(expected, 0xfefefe, 0), expected);
        }
    }
}
#[test]
fn mask_edges() {
    let mut pixels = [0; 15];
    let mut data = [0; 48];
    for line in data.chunks_exact_mut(4) {
        line[0] = 0x0f;
        line[3] = 255; // DWORD padding must not show up on an odd-width row.
    }
    resolve_mask(&data, 4, 5, &mut pixels);
    assert_eq!(&pixels[5..10], &[11, 234, 11, 0, 0]);
    data.fill(255);
    resolve_mask(&data, 4, 5, &mut pixels);
    assert_eq!(&pixels[6..9], &[255; 3]);
}
#[test]
fn mask_diagonal_symmetry() {
    let mut pixels = [0; 9];
    let mut data = [0; 48];
    for (i, row) in data.chunks_exact_mut(4).enumerate() {
        row[i / 8] = 128 >> (i % 8);
    }
    resolve_mask(&data, 4, 3, &mut pixels);
    assert_eq!(pixels[1], pixels[3]);
    assert_eq!(pixels[1], pixels[5]);
    assert!(pixels[1] > 0 && pixels[1] < pixels[4]);
    assert_eq!(pixels[2], 0);
}
#[cfg(test)]
mod style_tests {
    use super::*;
    #[test]
    fn rules_follow_line_spacing() {
        let mut rules = vec![];
        paper_rules(&mut rules, &Style::paper(), 14, 185, 59, 147, 28);
        assert_eq!(
            rules.iter().map(|r| r.j).collect::<Vec<_>>(),
            [86, 114, 142]
        );
        assert!(rules.iter().all(|r| r.i == 14 && r.w == 171 && r.h == 1));
    }
    #[test]
    fn tick_is_smoothed_and_centered() {
        for r in [8, 10, 12, 16] {
            let alpha: Vec<_> = (-r..=r)
                .flat_map(|x| (-r..=r).map(move |y| check_alpha(x, y, r)))
                .collect();
            assert!(alpha.contains(&255) && alpha.iter().any(|&a| a > 0 && a < 255));
            assert_eq!(check_alpha(-r, -r, r), 0);
        }
    }
    #[test]
    fn legacy_style_preserves_ink() {
        let s: Style = serde_json::from_str(r#"{"ink":1193046,"title_size":20}"#).unwrap();
        assert_eq!(tint(s.title_ink, s.ink), 0x123456);
        assert_eq!(s.title_size, 20);
        assert_eq!(s.density, 1);
        assert_eq!(s.heading_color, [AUTO; 6]);
        assert_eq!((s.layout, s.shape, s.fastener, s.sticker), (0, 0, 0, 0));
    }
    #[test]
    fn independent_colours() {
        let mut px = [255, 255, 255];
        let r = [
            Region::new(0, 0, 1, 1, 0xff0000, AUTO),
            Region::new(2, 0, 1, 1, 0x0000ff, AUTO),
        ];
        for paper in [0, 0xfff0e6db, 0x7f786653] {
            for shadow in [true, false] {
                let mut expanded = px.clone();
                let mut single = px.clone();
                shades(&mut expanded, 3, 1, &r, 0x00ff00, &[paper; 3], shadow, None);
                shades(&mut single, 3, 1, &r, 0x00ff00, &[paper], shadow, None);
                assert_eq!(single, expanded);
            }
        }
        shades(&mut px, 3, 1, &r, 0x00ff00, &[0; 3], false, None);
        assert_eq!(px, [0xffff0000, 0xff00ff00, 0xff0000ff]);
    }
}
