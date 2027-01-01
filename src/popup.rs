use super::theme::editor::*;
use super::*;
use std::rc::Rc;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture,
};
const PAGE_SIZE: usize = 8;
const WORKSPACES: i32 = 9;
const ASSIGN: i32 = 10;
const WORKSPACE_OPTIONS: i32 = 11;
const WORKSPACE_COLORS: i32 = 12;
const WORKSPACE_ICONS: i32 = 13;
const GROUP: i32 = 930;
const GROUP_COLOR: i32 = 940;
const GROUP_ICON: i32 = 941;
const GROUP_FAVORITE: i32 = 942;
const GROUP_RESET: i32 = 943;
const GROUP_UP: i32 = 944;
const GROUP_DOWN: i32 = 945;
const GROUP_BACK: i32 = 946;
const COLOR_CHOICE: i32 = 950;
const ICON_CHOICE: i32 = 960;
const WORKSPACE_COLOR_NAMES: [&str; 7] = ["自动", "珊瑚", "琥珀", "青绿", "湖蓝", "靛蓝", "紫藤"];
const WORKSPACE_ICONS_LIST: [(&str, &str); 7] = [
    ("自动", ""),
    ("文件夹", "\u{e8b7}"),
    ("公文包", "\u{e821}"),
    ("书本", "\u{e8a1}"),
    ("学习", "\u{e7be}"),
    ("生活", "\u{e80f}"),
    ("星标", "\u{e734}"),
];
const MANAGER: i32 = 3;
const NOTE: i32 = 1000;
const BATCH_MOVE: i32 = 922;
const CLEAR_SEARCH: i32 = 990;
const PREVIOUS_PAGE: i32 = 991;
const NEXT_PAGE: i32 = 992;
const MANAGER_FOOTER: i32 = -6;
const MANAGER_EMPTY: i32 = -7;
const POP: *const u16 = w!("LeafNote.Popover.6");
#[derive(Clone)]
struct Item {
    compact_height: Option<i32>,
    id: i32,
    icon: &'static str,
    name: String,
    hint: String,
    detail: String,
    tone: u8,
    disabled: bool,
}
impl Item {
    fn new(id: i32, icon: &'static str, name: &str, hint: &str) -> Self {
        Self {
            compact_height: None,
            id,
            icon,
            name: name.into(),
            hint: hint.into(),
            detail: String::new(),
            tone: 0,
            disabled: false,
        }
    }
    fn tone(mut self, tone: u8) -> Self {
        self.tone = tone;
        self
    }
    fn enabled(mut self, enabled: bool) -> Self {
        self.disabled = !enabled;
        self
    }
    fn height(&self) -> i32 {
        if let Some(height) = self.compact_height {
            return height;
        }
        match self.id {
            -2 => px(9),
            -3 => px(47),
            -4 => px(26),
            MANAGER_FOOTER => px(36),
            MANAGER_EMPTY => px(64),
            NOTE.. => px(57),
            _ => px(36),
        }
    }
}
#[derive(Clone)]
struct WorkspaceOptions {
    group: String,
    back_to_manager: bool,
}

#[derive(Clone, Copy)]
struct GroupDrag {
    source: i32,
    origin: POINT,
    moved: bool,
    target: i32,
}

impl GroupDrag {
    fn moved(self, pt: POINT) -> bool {
        self.moved
            || (pt.x - self.origin.x)
                .abs()
                .max((pt.y - self.origin.y).abs())
                >= px(4)
    }
}

#[derive(Clone)]
struct Pop {
    h: HWND,
    owner: HWND,
    search: HWND,
    search_font: HFONT,
    field_brush: HBRUSH,
    palette: (u32, u32, u32),
    checked: usize,
    items: Vec<Item>,
    selected: i32,
    page: i32,
    group_filter: usize,
    group_page_size: usize,
    groups: Vec<String>,
    workspace_options: Option<WorkspaceOptions>,
    drag: Option<GroupDrag>,
    ignore_up: bool,
    targets: Rc<[HWND]>,
    offset: usize,
    limit: usize,
    has_query: bool,
    can_batch: bool,
}
impl Pop {
    fn enabled(&self, id: i32) -> bool {
        (id != BATCH_MOVE || self.page != MANAGER || self.can_batch)
            && !self.items.iter().any(|item| item.id == id && item.disabled)
    }

    fn target(&self, id: i32) -> Option<HWND> {
        self.targets
            .get(self.offset + (id - NOTE) as usize)
            .copied()
            .filter(|h| V.with_borrow(|views| views.iter().any(|view| view.hw == *h)))
    }

    fn group(&self, id: i32) -> Option<&str> {
        if !matches!(self.page, WORKSPACES | ASSIGN) {
            return None;
        }
        id.checked_sub(GROUP)
            .and_then(|index| self.groups.get(index as usize))
            .map(String::as_str)
    }

    fn drop_target(&self, source: i32, target: i32) -> Option<&str> {
        let from = self.group(source)?;
        let to = self.group(target)?;
        (source != target && workspace::badge(from).favorite == workspace::badge(to).favorite)
            .then_some(to)
    }
}
thread_local! {static CURRENT:RefCell<Option<Pop>>=const{RefCell::new(None)};}
fn current() -> Option<Pop> {
    CURRENT.with_borrow(Clone::clone)
}
pub(super) unsafe fn close() {
    if let Some(p) = CURRENT.take() {
        DestroyWindow(p.h);
        if !p.field_brush.is_null() {
            DeleteObject(p.field_brush);
        }
        if !p.search_font.is_null() {
            DeleteObject(p.search_font);
        }
    }
}
fn split() -> Item {
    Item::new(-2, "", "", "")
}
fn workspace_icon(group: &str, icon: u8) -> &'static str {
    if icon == 0 {
        return workspace::icon(group);
    }
    WORKSPACE_ICONS_LIST
        .get(usize::from(icon))
        .map_or_else(|| workspace::icon(group), |choice| choice.1)
}

fn workspace_settings_rows(page: i32, group: &str) -> Vec<Item> {
    let row = Item::new;
    let badge = workspace::badge(group);
    let icon = workspace_icon(group, badge.icon);
    let label = workspace::label(group);
    let mut items = vec![
        row(
            GROUP_BACK,
            "\u{e72b}",
            &format!(
                "{} · {label}",
                match page {
                    WORKSPACE_COLORS => "分组颜色",
                    WORKSPACE_ICONS => "分组图标",
                    _ => "分组设置",
                }
            ),
            "返回",
        ),
        split(),
    ];
    match page {
        WORKSPACE_COLORS => {
            items.extend(WORKSPACE_COLOR_NAMES.iter().enumerate().map(|(i, name)| {
                row(
                    COLOR_CHOICE + i as i32,
                    "\u{e91f}",
                    name,
                    if i == badge.color as usize { "✓" } else { "" },
                )
                .tone(i as u8)
            }))
        }
        WORKSPACE_ICONS => items.extend(WORKSPACE_ICONS_LIST.iter().enumerate().map(
            |(i, (name, _))| {
                row(
                    ICON_CHOICE + i as i32,
                    workspace_icon(group, i as u8),
                    name,
                    if i == badge.icon as usize { "✓" } else { "" },
                )
                .tone(badge.color)
            },
        )),
        _ => {
            let (up, down) = workspace::neighbors(group);
            items.extend([
                row(
                    GROUP_COLOR,
                    "\u{e790}",
                    "颜色",
                    WORKSPACE_COLOR_NAMES[badge.color as usize],
                )
                .tone(badge.color),
                row(
                    GROUP_ICON,
                    icon,
                    "图标",
                    WORKSPACE_ICONS_LIST[badge.icon as usize].0,
                )
                .tone(badge.color),
                row(
                    GROUP_FAVORITE,
                    if badge.favorite {
                        "\u{e735}"
                    } else {
                        "\u{e734}"
                    },
                    if badge.favorite {
                        "取消收藏"
                    } else {
                        "收藏分组"
                    },
                    "",
                ),
                row(GROUP_RESET, "\u{e777}", "恢复自动样式", "")
                    .enabled(badge.color != 0 || badge.icon != 0),
                row(GROUP_UP, "\u{e74a}", "上移", "").enabled(up.is_some()),
                row(GROUP_DOWN, "\u{e74b}", "下移", "").enabled(down.is_some()),
            ]);
        }
    }
    items
}
unsafe fn rows(owner: HWND, page: i32) -> Vec<Item> {
    let row = Item::new;
    let add = row(
        1,
        "\u{e710}",
        "新建便签",
        if owner == HOST.get() { "" } else { "Ctrl+N" },
    );
    match page {
        14 => {
            let mut list = vec![
                row(
                    900,
                    "\u{e72b}",
                    "关联文件",
                    if files::editing(owner) {
                        "编辑中"
                    } else {
                        "Markdown"
                    },
                ),
                split(),
                row(870, "\u{e710}", "添加 Markdown 文件…", "可多选"),
            ];
            if files::linked(owner) {
                list.push(row(877, "\u{e8fd}", "切换文档", "Ctrl+Tab"));
            }
            if files::active(owner) {
                list.extend([
                    row(871, "\u{e70f}", "返回便签正文", ""),
                    split(),
                    row(875, "\u{e8a5}", "用记事本编辑", ""),
                    row(876, "\u{e8b7}", "打开所在位置", ""),
                    row(872, "\u{e72c}", "立即刷新", "").enabled(!files::editing(owner)),
                    row(874, "\u{e71b}", "重新关联…", ""),
                    row(878, "\u{e72b}", "标签左移", ""),
                    row(879, "\u{e72a}", "标签右移", ""),
                    row(873, "\u{e711}", "关闭当前标签", "保留原文件"),
                ]);
            } else {
                list.push(row(-4, "", "也可拖入项目文件夹或 MD 文件", ""));
            }
            list
        }
        1 => {
            let (md, todo) = with(owner, |v| (v.n.markdown, v.n.todo));
            vec![
                row(900, "\u{e72b}", "内容模式", ""),
                split(),
                row(
                    161,
                    "\u{e8d2}",
                    "纯文本",
                    if !md && !todo { "✓" } else { "" },
                ),
                row(162, "\u{e943}", "Markdown", if md { "✓" } else { "" }),
                row(163, "\u{e73a}", "待办清单", if todo { "✓" } else { "" }),
            ]
        }
        4 => {
            let name = panels::caption(owner);
            let current = with(owner, |v| {
                v.n.page().map(|p| p.name().to_owned()).unwrap_or_default()
            });
            let mut items = vec![row(900, "\u{e72b}", "内容版式", "Ctrl+L"), split()];
            for (i, (icon, title)) in [
                ("\u{e8a5}", "普通正文"),
                ("\u{e80a}", "四方格"),
                ("\u{e8a1}", "康奈尔"),
                ("\u{e8fd}", "看板"),
                ("\u{e787}", "周计划"),
            ]
            .iter()
            .enumerate()
            {
                items.push(row(
                    400 + i as i32,
                    icon,
                    title,
                    if current == *title || i == 0 && name.is_none() {
                        "✓"
                    } else {
                        ""
                    },
                ));
            }
            items.push(split());
            items.push(row(405, "\u{e8e5}", "导入版式…", ""));
            if name.is_some() {
                items.push(row(406, "\u{e74e}", "导出版式…", "不含正文"))
            }
            if with(owner, |v| {
                v.n.pages
                    .iter()
                    .any(|p| !["四方格", "康奈尔", "看板", "周计划"].contains(&p.name()))
            }) {
                items.push(row(908, "\u{e8b7}", "已导入的版式", "›"))
            }
            items
        }
        5 => vec![
            row(900, "\u{e72b}", "当前分区", ""),
            split(),
            row(410, "\u{e70f}", "修改分区名称", ""),
            row(411, "\u{e8a5}", "编辑内容", ""),
            row(412, "\u{e7c3}", "左右拆分", ""),
            row(413, "\u{e7c4}", "上下拆分", ""),
            row(414, "\u{e8a1}", "合并相邻分区", ""),
            split(),
            row(415, "", "纯文本", ""),
            row(416, "", "Markdown", ""),
            row(417, "", "待办", ""),
            row(418, "", "看板列", ""),
            split(),
            row(419, "", "分区字体…", ""),
            row(420, "", "文字颜色…", ""),
            row(421, "", "分区底色…", ""),
            row(422, "", "跟随主题外观", ""),
        ],
        6 => with(owner, |v| {
            let mut items = vec![row(906, "\u{e72b}", "已导入的版式", ""), split()];
            for (i, p) in v.n.pages.iter().enumerate() {
                if !["四方格", "康奈尔", "看板", "周计划"].contains(&p.name()) {
                    items.push(row(
                        430 + i as i32,
                        "",
                        p.name(),
                        if v.n.active == i + 1 { "✓" } else { "" },
                    ))
                }
            }
            items
        }),
        7 => {
            let opacity = with(owner, |v| v.n.style.as_ref().unwrap().opacity);
            let mut items = vec![
                row(900, "\u{e72b}", "背景不透明度", &format!("{opacity}%")),
                split(),
            ];
            for value in [100u8, 95, 90, 85, 80, 70, 50, 0] {
                items.push(row(
                    60 + i32::from(value / 5),
                    "",
                    &format!("{value}%"),
                    if opacity == value { "✓" } else { "" },
                ));
            }
            items
        }
        2 => vec![
            row(-1, "\u{e74d}", &format!("删除「{}」？", caption(owner)), ""),
            row(-4, "", "可从托盘的回收站恢复。", ""),
            split(),
            row(902, "\u{e711}", "取消", "Esc"),
            row(25, "\u{e74d}", "移入回收站", ""),
        ],
        8 => vec![
            row(900, "\u{e72b}", "全局快捷键", ""),
            split(),
            row(915, "\u{e710}", "快速记录", &hotkeys::hint(0)),
            row(916, "\u{e890}", "显示或隐藏全部", &hotkeys::hint(1)),
            row(917, "\u{e721}", "搜索便签", &hotkeys::hint(2)),
            row(899, "\u{e8fd}", "切换工作区", &hotkeys::hint(3)),
            split(),
            row(-4, "", "点击设置，清空输入可停用", ""),
        ],
        WORKSPACES => vec![
            row(900, "\u{e72b}", "切换工作区", "右键设置 · 拖动排序"),
            row(
                925,
                "\u{e8a1}",
                "全部便签",
                if workspace::current().is_none() {
                    "✓  [0]"
                } else {
                    "[0]"
                },
            ),
            split(),
            if let Some(previous) = workspace::previous() {
                let label = previous.as_deref().map_or("全部便签", workspace::label);
                let badge = previous
                    .as_deref()
                    .map(workspace::badge)
                    .unwrap_or_default();
                row(
                    929,
                    previous
                        .as_deref()
                        .map_or("\u{e8a1}", |group| workspace_icon(group, badge.icon)),
                    &format!("恢复上次 · {label}"),
                    "[9]",
                )
                .tone(badge.color)
            } else {
                row(-4, "", "切换后可恢复上次工作区。", "")
            },
        ],
        ASSIGN => {
            let group = with(owner, |v| v.n.group.clone());
            let mut items = vec![
                row(
                    900,
                    "\u{e72b}",
                    &format!("分组 · {}", workspace::label(&group)),
                    "",
                ),
                row(928, "\u{e890}", "仅显示本组", ""),
                row(922, "\u{e710}", "新建分组并移入…", ""),
            ];
            if !group.is_empty() {
                items.push(row(924, "\u{e70f}", "重命名整个分组…", ""));
                items.push(row(923, "\u{e8de}", "移至未分组", ""));
            }
            items.push(split());
            items
        }
        MANAGER => vec![
            row(
                920,
                "\u{e8fd}",
                &format!(
                    "工作区 · {}",
                    workspace::current()
                        .as_deref()
                        .map(workspace::label)
                        .unwrap_or("全部便签")
                ),
                "",
            ),
            Item::new(-3, "", "", ""),
            row(BATCH_MOVE, "\u{e8fd}", "批量移动搜索结果…", ""),
        ],
        _ if owner == HOST.get() => vec![
            add,
            row(920, "\u{e8fd}", "切换工作区", "›"),
            row(903, "\u{e8fd}", "管理便签", &handles().len().to_string()),
            split(),
            row(4, "\u{e890}", "显示全部", ""),
            row(5, "\u{e891}", "隐藏全部", ""),
            split(),
            row(910, "\u{e74d}", "回收站", "›"),
            row(911, "\u{e81c}", "历史版本", "›"),
            row(912, "\u{e74e}", "导出全部便签…", ""),
            row(913, "\u{e8e5}", "从备份恢复…", ""),
            split(),
            row(919, "\u{e713}", "全局设置", ""),
            row(914, "\u{e765}", "全局快捷键", "›"),
            row(
                6,
                "\u{e713}",
                "开机启动",
                if startup().exists() { "✓" } else { "" },
            ),
            row(
                7,
                "\u{e7e8}",
                "保存并退出",
                concat!("v", env!("CARGO_PKG_VERSION")),
            ),
        ],
        _ => {
            let viewing = files::active(owner);
            if files::editing(owner) {
                return vec![
                    row(882, "\u{e74e}", "保存到原文件", "Ctrl+S"),
                    row(883, "\u{e792}", "另存为副本…", "Ctrl+Shift+S"),
                    row(884, "\u{e711}", "放弃本次编辑…", "Esc"),
                    split(),
                    row(869, "\u{e71b}", "关联文件", "MD  ›"),
                    row(871, "\u{e72b}", "返回便签正文", "保存并返回"),
                ];
            }
            let (top, fold, md, todo) =
                with(owner, |v| (v.n.top, v.n.fold, v.n.markdown, v.n.todo));
            let mut list = vec![
                add,
                row(921, "\u{e8fd}", "便签分组", "›"),
                row(
                    869,
                    "\u{e71b}",
                    "关联文件",
                    if files::linked(owner) {
                        "MD  ›"
                    } else {
                        "›"
                    },
                ),
                if viewing {
                    row(871, "\u{e72b}", "返回便签正文", "")
                } else {
                    row(47, "\u{e70f}", "修改标题", "F2")
                },
                row(2, "\u{e718}", "窗口置顶", if top { "✓" } else { "关" }),
                row(
                    3,
                    if fold { "\u{e70d}" } else { "\u{e70e}" },
                    if fold { "展开便签" } else { "折叠便签" },
                    "",
                ),
                split(),
                row(
                    906,
                    "\u{e80a}",
                    "内容版式",
                    &with(owner, |v| {
                        format!("{}  ›", v.n.page().map(|p| p.name()).unwrap_or("普通正文"))
                    }),
                )
                .enabled(!viewing),
                if panels::active(owner) {
                    row(
                        907,
                        "\u{e70f}",
                        "分区设置",
                        &with(owner, |v| {
                            format!(
                                "{}  ›",
                                v.n.page()
                                    .unwrap()
                                    .title()
                                    .chars()
                                    .take(6)
                                    .collect::<String>()
                            )
                        }),
                    )
                } else {
                    row(
                        901,
                        "\u{e8a1}",
                        "内容模式",
                        if md {
                            "Markdown   ›"
                        } else if todo {
                            "待办清单   ›"
                        } else {
                            "纯文本   ›"
                        },
                    )
                }
                .enabled(!viewing),
                row(
                    909,
                    "\u{e81e}",
                    "背景不透明度",
                    &with(owner, |v| {
                        format!("{}%  ›", v.n.style.as_ref().unwrap().opacity)
                    }),
                ),
                row(918, "\u{e80a}", "资源中心", ""),
                row(150, "\u{e790}", "设置中心", "Ctrl+E"),
                row(904, "\u{e712}", "更多设置", "›"),
                split(),
                row(-4, "\u{e2b1}", "快速配色", ""),
                row(-5, "", "", ""),
                split(),
                row(905, "\u{e74d}", "删除便签…", ""),
            ];
            if viewing {
                list.retain(|row| !matches!(row.id, 901 | 906 | 907));
                let locked = files::locked(owner);
                let readable = files::readable(owner);
                let lock = with(owner, |v| v.n.files.locked);
                list.splice(
                    4..4,
                    [
                        row(
                            880,
                            "\u{e70f}",
                            "编辑当前文件",
                            if locked { "只读" } else { "写回原件" },
                        )
                        .enabled(!locked && readable),
                        row(883, "\u{e792}", "另存为副本…", "Ctrl+Shift+S").enabled(readable),
                        row(
                            881,
                            "\u{e72e}",
                            "只读锁定",
                            if lock {
                                "✓"
                            } else if locked {
                                "文件只读"
                            } else {
                                "关"
                            },
                        )
                        .enabled(lock || !locked),
                        split(),
                    ],
                );
            }
            list
        }
    }
}
pub unsafe fn layouts(h: HWND) {
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    open(h, 4, pt)
}
pub(super) unsafe fn search(h: HWND) {
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    open(h, MANAGER, pt);
}
pub(super) unsafe fn switcher(h: HWND) {
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    open(h, WORKSPACES, pt);
}
pub unsafe fn menu(h: HWND) {
    if h != HOST.get() && !files::editing(h) {
        edit(h, false);
    }
    let mut pt = zeroed();
    GetCursorPos(&mut pt);
    open(h, 0, pt);
}
unsafe fn open(owner: HWND, page: i32, pt: POINT) {
    open_at(owner, page, pt, 0)
}
unsafe fn open_at(owner: HWND, page: i32, pt: POINT, offset: usize) {
    open_popup(owner, page, pt, offset, None);
}
unsafe fn open_popup(
    owner: HWND,
    page: i32,
    pt: POINT,
    offset: usize,
    options: Option<WorkspaceOptions>,
) {
    let from_manager = matches!(page, ASSIGN | WORKSPACES)
        && (options
            .as_ref()
            .is_some_and(|options| options.back_to_manager)
            || current()
                .is_some_and(|p| p.page == MANAGER || (p.page == page && p.items[0].id == 903)));
    close();
    let _scale = display::at(pt);
    let mut items = if matches!(page, WORKSPACE_OPTIONS | WORKSPACE_COLORS | WORKSPACE_ICONS) {
        let Some(options) = &options else { return };
        workspace_settings_rows(page, &options.group)
    } else {
        rows(owner, page)
    };
    if from_manager {
        items[0].id = 903;
    }
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
    let a = info.rcWork;
    let mut groups = if page == MANAGER {
        workspace::ordered()
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    } else {
        vec![]
    };
    let mut start = offset;
    let mut selected_id = 0;
    let mut group_page_size = 0;
    if matches!(page, WORKSPACES | ASSIGN) {
        let selected = if page == ASSIGN {
            Some(with(owner, |v| v.n.group.clone()))
        } else {
            workspace::current()
        };
        let mut entries = workspace::ordered();
        if page == ASSIGN {
            entries.retain(|(group, _)| !group.is_empty() && selected.as_ref() != Some(group));
        }
        if entries.is_empty() {
            items.pop();
            items.push(Item::new(
                -4,
                "",
                if page == WORKSPACES {
                    "暂无便签可切换。"
                } else {
                    "暂无其他分组。"
                },
                "",
            ));
        } else if page == WORKSPACES && entries.len() == 1 && entries[0].0.is_empty() {
            if let Some(hint) = items.last_mut().filter(|item| item.id == -4) {
                hint.name = "便签尚未分组。".into();
            }
        }
        let space = a.bottom - a.top - px(16) - items.iter().map(Item::height).sum::<i32>();
        let size = (space / px(36) - 2).clamp(1, 8) as usize;
        group_page_size = size;
        start = options
            .as_ref()
            .and_then(|options| {
                entries
                    .iter()
                    .position(|(group, _)| *group == options.group)
            })
            .map_or(offset, |index| index / size * size)
            .min(entries.len().saturating_sub(1) / size * size);
        if start > 0 {
            items.push(Item::new(926, "\u{e70e}", "上一页", ""));
        }
        let more = start + size < entries.len();
        for (key, count) in entries.into_iter().skip(start).take(size) {
            let id = GROUP + groups.len() as i32;
            let check = if selected.as_ref() == Some(&key) {
                "✓  "
            } else {
                ""
            };
            let badge = workspace::badge(&key);
            let star = if badge.favorite { "★  " } else { "" };
            let shortcut = if page == WORKSPACES {
                format!("  [{}]", groups.len() + 1)
            } else {
                String::new()
            };
            items.push(
                Item::new(
                    id,
                    workspace_icon(&key, badge.icon),
                    workspace::label(&key),
                    &format!("{star}{check}{count}{shortcut}"),
                )
                .tone(badge.color),
            );
            if options.as_ref().is_some_and(|options| options.group == key) {
                selected_id = id;
            }
            groups.push(key);
        }
        if more {
            items.push(Item::new(927, "\u{e70d}", "下一页", ""));
        }
    }
    if matches!(
        page,
        0 | 14 | WORKSPACES | ASSIGN | WORKSPACE_OPTIONS | WORKSPACE_COLORS | WORKSPACE_ICONS
    ) {
        // Keep both paging actions reachable on short, highly scaled desktops.
        let rows = items.iter().filter(|r| r.id > 0).count() as i32;
        let fixed = items
            .iter()
            .filter(|r| r.id <= 0)
            .map(Item::height)
            .sum::<i32>();
        let available = (a.bottom - a.top - px(16) - fixed) / rows.max(1);
        if available < px(36) {
            for row in items.iter_mut().filter(|r| r.id > 0) {
                row.compact_height = Some(available.max(1));
            }
        }
    }
    let w = px(if page == MANAGER {
        384
    } else if matches!(
        page,
        8 | 14 | WORKSPACES | ASSIGN | WORKSPACE_OPTIONS | WORKSPACE_COLORS | WORKSPACE_ICONS
    ) {
        340
    } else {
        238
    })
    .min(a.right - a.left);
    let chrome = items.iter().map(Item::height).sum::<i32>() + px(16);
    let footer = Item::new(MANAGER_FOOTER, "", "", "").height();
    let row_height = Item::new(NOTE, "", "", "").height();
    let limit =
        ((a.bottom - a.top - chrome - footer) / row_height).clamp(1, PAGE_SIZE as i32) as usize;
    let height = if page == MANAGER {
        chrome + footer + (row_height * handles().len().min(limit) as i32).max(px(64))
    } else {
        chrome
    };
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        POP,
        if page == MANAGER {
            w!("轻笺便签管理中心")
        } else {
            w!("轻笺菜单")
        },
        WS_POPUP | WS_CLIPCHILDREN,
        pt.x.min(a.right - w).max(a.left),
        pt.y.min(a.bottom - height).max(a.top),
        w,
        height,
        nil(),
        nil(),
        GetModuleHandleW(null()),
        null(),
    );
    if h.is_null() {
        return;
    }
    let search = if page == MANAGER {
        CreateWindowExW(
            0,
            w!("EDIT"),
            null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            px(42),
            px(54),
            w - px(91),
            px(22),
            h,
            nil(),
            GetModuleHandleW(null()),
            null(),
        )
    } else {
        nil()
    };
    if page == MANAGER && search.is_null() {
        DestroyWindow(h);
        return;
    }
    let search_font = if page == MANAGER {
        ui_font(14, ANTIALIASED_QUALITY as u32)
    } else {
        nil()
    };
    let palette = menu_palette((owner != HOST.get()).then(|| colors(owner)));
    let field_brush = if page == MANAGER {
        CreateSolidBrush(rgb(field_color(palette.0)))
    } else {
        nil()
    };
    CURRENT.set(Some(Pop {
        search_font,
        field_brush,
        palette,
        checked: if page == 0 && owner != HOST.get() {
            quick(owner)
        } else {
            99
        },
        h,
        owner,
        items,
        page,
        search,
        selected: selected_id,
        targets: Rc::default(),
        groups,
        group_filter: 0,
        group_page_size,
        workspace_options: options.filter(|_| page != WORKSPACES),
        drag: None,
        ignore_up: false,
        offset: start,
        limit,
        has_query: false,
        can_batch: false,
    }));
    let round = 2i32;
    DwmSetWindowAttribute(h, 33, (&round as *const i32).cast(), 4);
    if page == MANAGER {
        input::observe(search);
        SendMessageW(search, WM_SETFONT, search_font as usize, 1);
        if SendMessageW(
            search,
            0x1501,
            1,
            w!("搜索分组、标题或正文").addr() as isize,
        ) == 0
        {
            SetWindowSubclass(search, Some(search_cue), 2, 0);
        }
        filter(true, 0);
    }
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(if page == MANAGER { search } else { h });
}
unsafe extern "system" fn search_cue(
    h: HWND,
    message: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    if message == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(search_cue), id);
    }
    let result = DefSubclassProc(h, message, w, l);
    if matches!(message, WM_PAINT | WM_PRINTCLIENT) && GetWindowTextLengthW(h) == 0 {
        if let Some(p) = current().filter(|p| p.search == h) {
            let dc = if message == WM_PAINT {
                GetDC(h)
            } else {
                w as HDC
            };
            if !dc.is_null() {
                let old_font = SelectObject(dc, p.search_font);
                let old_mode = SetBkMode(dc, TRANSPARENT as i32);
                let old_ink = GetTextColor(dc);
                let r = rect(h);
                draw_text(
                    dc,
                    "搜索分组、标题或正文",
                    2,
                    0,
                    r.right,
                    r.bottom,
                    theme::mix(field_color(p.palette.0), p.palette.1, 144),
                    DT_NOPREFIX,
                );
                SetTextColor(dc, old_ink);
                SetBkMode(dc, old_mode);
                SelectObject(dc, old_font);
                if message == WM_PAINT {
                    ReleaseDC(h, dc);
                }
            }
        }
    }
    result
}
pub unsafe fn register(inst: HINSTANCE) {
    let cls = WNDCLASSW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(proc_popup),
        hInstance: inst,
        hCursor: LoadCursorW(nil(), IDC_ARROW),
        lpszClassName: POP,
        ..zeroed()
    };
    RegisterClassW(&cls);
}
fn compact_line(line: &str) -> String {
    let mut chars = line.trim_start_matches("# ").chars();
    let mut text: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

fn match_note(
    cap: &str,
    body: &str,
    terms: &[&str],
    inferred_title: bool,
) -> Option<(String, String)> {
    let title_key = cap.to_lowercase();
    if terms.iter().any(|term| !title_key.contains(term)) {
        let body_key = body.to_lowercase();
        if !terms
            .iter()
            .all(|term| title_key.contains(term) || body_key.contains(term))
        {
            return None;
        }
    }
    let mut lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    let name = if inferred_title {
        compact_line(lines.next().unwrap_or("空白便签"))
    } else {
        compact_line(cap)
    };
    let detail = if terms.is_empty() {
        lines.next()
    } else {
        let first = lines.clone().next();
        lines
            .find(|line| {
                let key = line.to_lowercase();
                terms.iter().any(|term| key.contains(term))
            })
            .or(first)
    };
    Some((name, detail.map(compact_line).unwrap_or_default()))
}

fn manager_range(visible: usize, total: usize, searching: bool) -> String {
    if searching {
        format!("匹配 {visible} / {total} 张")
    } else {
        format!("共 {total} 张便签")
    }
}

unsafe fn filter(reset: bool, delta: i32) {
    let Some(mut p) = current() else {
        return;
    };
    let q = contents(p.search).to_lowercase();
    let terms = q.split_whitespace().collect::<Vec<_>>();
    p.has_query = !terms.is_empty();
    let mut list = vec![];
    let notes = handles();
    for &h in &notes {
        let key = with(h, |v| v.n.group.clone());
        if p.group_filter != 0 && p.groups.get(p.group_filter - 1) != Some(&key) {
            continue;
        }
        let cap = caption(h);
        let mut body = files::local_body(h);
        let custom_title = with(h, |v| {
            if !v.n.files.empty() {
                body.push('\n');
                body.push_str(&v.n.files.names());
            }
            for p in &v.n.pages {
                body.push('\n');
                body.push_str(&p.search());
            }
            !v.n.title.is_empty()
        });
        let inferred_title = !custom_title && matches!(cap.as_str(), "轻笺" | "待办清单");
        let group = workspace::label(&key).to_owned();
        let lower = group.to_lowercase();
        let remaining = terms
            .iter()
            .copied()
            .filter(|term| !lower.contains(*term))
            .collect::<Vec<_>>();
        if let Some((name, detail)) = match_note(&cap, &body, &remaining, inferred_title) {
            let detail = if detail.is_empty() {
                group
            } else {
                format!("{group} · {detail}")
            };
            list.push((h, name, detail));
        }
    }
    let matches = list.len();
    let limit = p.limit;
    p.offset = if reset {
        0
    } else {
        (p.offset as i32 + delta).max(0) as usize
    }
    .min(matches.saturating_sub(1) / limit * limit);
    p.items.truncate(3);
    p.targets = list.iter().map(|(h, _, _)| *h).collect();
    p.selected = 0;
    let searching = p.has_query;
    p.can_batch = searching && matches > 0;
    p.items[0].hint = manager_range(matches, notes.len(), searching || p.group_filter != 0);
    p.items[2].hint = if searching {
        format!("{matches} 张")
    } else {
        "先搜索".into()
    };
    for (index, (h, name, detail)) in list.into_iter().skip(p.offset).take(limit).enumerate() {
        let shown = IsWindowVisible(h) != 0;
        let group = with(h, |v| v.n.group.clone());
        let badge = workspace::badge(&group);
        let mut item = Item::new(
            NOTE + index as i32,
            workspace_icon(&group, badge.icon),
            &name,
            if shown { "已显示" } else { "已隐藏" },
        );
        item.tone = group_tone(&group, badge.color);
        item.detail = detail;
        p.items.push(item);
    }
    if matches == 0 {
        let mut item = if notes.is_empty() {
            Item::new(MANAGER_EMPTY, "", "还没有便签", "")
        } else {
            Item::new(MANAGER_EMPTY, "", "未找到匹配的便签", "")
        };
        if !notes.is_empty() {
            item.detail = "试试其他关键词，或清除搜索".into();
        }
        p.items.push(item);
    }
    let footer = if matches > limit {
        format!(
            "{}–{} / {} 张",
            p.offset + 1,
            (p.offset + limit).min(matches),
            matches
        )
    } else if matches > 0 {
        "Enter 打开    Shift+Enter 切换显隐".into()
    } else {
        String::new()
    };
    p.items.push(Item::new(MANAGER_FOOTER, "", &footer, ""));
    let h = p.h;
    let height = p.items.iter().map(Item::height).sum::<i32>() + px(16);
    CURRENT.set(Some(p));
    let r = rect(h);
    if height != r.bottom {
        SetWindowPos(
            h,
            nil(),
            0,
            0,
            r.right,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    InvalidateRect(h, null(), 1);
}
unsafe fn open_workspace_options(p: &Pop, id: i32) {
    let Some(group) = p.group(id) else { return };
    open_popup(
        p.owner,
        WORKSPACE_OPTIONS,
        popup_origin(p.h),
        p.offset,
        Some(WorkspaceOptions {
            group: group.to_owned(),
            back_to_manager: p.items[0].id == 903,
        }),
    );
}

unsafe fn popup_origin(h: HWND) -> POINT {
    let mut bounds = zeroed();
    GetWindowRect(h, &mut bounds);
    POINT {
        x: bounds.left,
        y: bounds.top,
    }
}

unsafe fn workspace_option(p: &Pop, options: &WorkspaceOptions, id: i32, pt: POINT) {
    use workspace::Change;
    let mut destination = WORKSPACE_OPTIONS;
    let group = &options.group;
    let mut badge = workspace::badge(group);
    let change = match (p.page, id) {
        (WORKSPACE_OPTIONS, GROUP_BACK) => {
            open_popup(p.owner, WORKSPACES, pt, p.offset, Some(options.clone()));
            return;
        }
        (_, GROUP_BACK) => None,
        (WORKSPACE_OPTIONS, GROUP_COLOR) => {
            destination = WORKSPACE_COLORS;
            None
        }
        (WORKSPACE_OPTIONS, GROUP_ICON) => {
            destination = WORKSPACE_ICONS;
            None
        }
        (WORKSPACE_OPTIONS, GROUP_UP | GROUP_DOWN) => {
            let (up, down) = workspace::neighbors(group);
            let Some(target) = (if id == GROUP_UP { up } else { down }) else {
                return;
            };
            Some(Change::Reorder(group.clone(), target))
        }
        (WORKSPACE_OPTIONS, GROUP_FAVORITE | GROUP_RESET)
        | (WORKSPACE_COLORS, COLOR_CHOICE..=956)
        | (WORKSPACE_ICONS, ICON_CHOICE..=966) => {
            match id {
                GROUP_FAVORITE => badge.favorite = !badge.favorite,
                GROUP_RESET => {
                    badge.color = 0;
                    badge.icon = 0;
                }
                COLOR_CHOICE..=956 => badge.color = (id - COLOR_CHOICE) as u8,
                ICON_CHOICE..=966 => badge.icon = (id - ICON_CHOICE) as u8,
                _ => unreachable!(),
            }
            (badge != workspace::badge(group)).then(|| Change::Customize(group.clone(), badge))
        }
        _ => return,
    };
    if let Some(change) = change {
        if let Err(error) = workspace::apply(change) {
            close();
            warn(error);
        }
    }
    open_popup(p.owner, destination, pt, p.offset, Some(options.clone()));
}

unsafe fn invoke(p: &Pop, id: i32, side: bool) {
    if id <= 0 || !p.enabled(id) {
        return;
    }
    let h = p.owner;
    if h != HOST.get() && !handles().contains(&h) {
        close();
        return;
    }
    let pt = popup_origin(p.h);
    if let Some(options) = &p.workspace_options {
        workspace_option(p, options, id, pt);
        return;
    }
    match id {
        FILTER_ALL..=FILTER_MORE if p.page == MANAGER => {
            let first = p.group_filter.saturating_sub(1) / 3 * 3;
            let choice = match id {
                FILTER_ALL => 0,
                FILTER_MORE if first + 3 >= p.groups.len() => 1,
                FILTER_MORE => first + 4,
                _ => first + (id - FILTER_ALL) as usize,
            };
            filter_group(p, choice);
            return;
        }
        CLEAR_SEARCH => {
            SetWindowTextW(p.search, w!(""));
            SetFocus(p.search);
            return;
        }
        PREVIOUS_PAGE | NEXT_PAGE => {
            let step = p.limit as i32;
            filter(false, if id == PREVIOUS_PAGE { -step } else { step });
            return;
        }
        _ => {}
    }
    if id == BATCH_MOVE && p.page == MANAGER {
        let targets = p.targets.to_vec();
        close();
        let Some(name) = theme::prompt(HOST.get(), "批量移动搜索结果", "") else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            return warn("分组名称不能为空。");
        }
        if let Err(error) = workspace::apply(workspace::Change::MoveMany(targets, name)) {
            warn(error);
        }
        return;
    }
    if (920..=937).contains(&id) {
        use workspace::Change;
        match id {
            920 => return open(h, WORKSPACES, pt),
            921 => return open(h, ASSIGN, pt),
            926 => return open_at(h, p.page, pt, p.offset.saturating_sub(p.group_page_size)),
            927 => return open_at(h, p.page, pt, p.offset + p.groups.len()),
            929 if workspace::previous().is_none() => return,
            _ => {}
        }
        close();
        let change = match id {
            922 | 924 => {
                let old = with(h, |v| v.n.group.clone());
                let owner = if IsWindowVisible(h) == 0 {
                    HOST.get()
                } else {
                    h
                };
                let Some(name) = (if id == 924 {
                    theme::prompt(owner, "重命名整个分组", &old)
                } else {
                    theme::prompt(owner, "新建或移入分组", "")
                }) else {
                    return;
                };
                if !handles().contains(&h) {
                    return;
                }
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return warn("分组名称不能为空。");
                }
                if id == 924 {
                    Change::Rename(old, name)
                } else {
                    Change::Move(h, name)
                }
            }
            923 => Change::Move(h, String::new()),
            925 => Change::Switch(None),
            928 => Change::Switch(Some(with(h, |v| v.n.group.clone()))),
            929 => {
                let Some(previous) = workspace::previous() else {
                    return;
                };
                Change::Switch(previous)
            }
            930..=937 => {
                let Some(group) = p.groups.get((id - 930) as usize).cloned() else {
                    return;
                };
                if p.page == WORKSPACES {
                    Change::Switch(Some(group))
                } else {
                    Change::Move(h, group)
                }
            }
            _ => return,
        };
        if let Err(error) = workspace::apply(change) {
            warn(error);
        }
        return;
    }
    if id >= NOTE {
        if let Some(a) = p.target(id) {
            let hide = side && IsWindowVisible(a) != 0;
            if !side {
                close();
            }
            ShowWindow(
                a,
                if hide {
                    SW_HIDE
                } else if side {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_SHOW
                },
            );
            if !hide {
                mode(a);
                if !side {
                    SetForegroundWindow(a);
                }
            }
            if side && current().is_some() {
                let shown = IsWindowVisible(a) != 0;
                CURRENT.with_borrow_mut(|v| {
                    if let Some(menu) = v {
                        if let Some(item) = menu.items.iter_mut().find(|item| item.id == id) {
                            item.hint = if shown { "已显示" } else { "已隐藏" }.into();
                        }
                    }
                });
                InvalidateRect(p.h, null(), 0);
            }
        }
        return;
    }
    if id == 869 {
        open(h, 14, pt);
        return;
    }
    if (880..=884).contains(&id) {
        close();
        match id {
            880 => {
                files::begin_edit(h);
            }
            881 => files::toggle_lock(h),
            882 => {
                if files::editing(h) {
                    theme::edit(h, false);
                }
            }
            883 => files::save_as(h),
            884 => files::discard(h),
            _ => {}
        }
        return;
    }
    if (870..=879).contains(&id) {
        close();
        files::command(h, id);
        return;
    }
    if (906..=909).contains(&id) {
        open(h, id - 902, pt);
        return;
    }
    if (900..=903).contains(&id) {
        if id == 902 {
            close();
        } else {
            open(if id == 903 { HOST.get() } else { h }, id - 900, pt);
        }
        return;
    }
    if h == HOST.get() && (id == 899 || (914..=917).contains(&id)) {
        if id != 914 {
            close();
            hotkeys::configure(h, if id == 899 { 3 } else { (id - 915) as usize });
        }
        open(h, 8, pt);
        return;
    }
    if id == 905 {
        open(h, 2, pt);
        return;
    }
    close();
    if h != HOST.get() {
        SetForegroundWindow(h);
    }
    if id == 904 {
        advanced(h);
        return;
    }
    action(h, id);
}
// Manager filters only narrow the list. Workspace switching changes the
// desktop and therefore has a separate control and message path.
const FILTER_ALL: i32 = 980;
const FILTER_MORE: i32 = 984;
const ACTION_WIDTH: i32 = 74;
const BATCH_WIDTH: i32 = 115;

fn group_tone(group: &str, explicit: u8) -> u8 {
    if explicit != 0 || group.is_empty() {
        return explicit;
    }
    match workspace::icon(group) {
        "\u{e80f}" => 2,
        "\u{e821}" => 5,
        "\u{e8a1}" => 3,
        "\u{e7be}" => 4,
        _ => 6,
    }
}

fn filter_tabs(width: i32, n: usize, choice: usize) -> Vec<(i32, i32, usize)> {
    let left = px(12);
    let end = width - px(BATCH_WIDTH + 4);
    let mut tabs = Vec::with_capacity(5);
    let first = choice.saturating_sub(1) / 3 * 3;
    let start = left + px(47);
    tabs.push((left, start, 0));
    let count = n.saturating_sub(first).min(3);
    let right = if n > 3 { end - px(26) } else { end };
    let step = ((right - start) / 3).max(1);
    for i in 0..count as i32 {
        tabs.push((
            start + step * i,
            start + step * (i + 1),
            first + i as usize + 1,
        ));
    }
    if n > 3 {
        tabs.push((right, end, usize::MAX));
    }
    tabs
}

unsafe fn filter_group(p: &Pop, choice: usize) {
    CURRENT.with_borrow_mut(|now| {
        if let Some(active) = now.as_mut().filter(|a| a.h == p.h) {
            active.group_filter = choice.min(active.groups.len());
        }
    });
    filter(true, 0);
}

fn switcher_rect(width: i32, y: i32, height: i32) -> RECT {
    RECT {
        left: width - px(144),
        right: width - px(14),
        top: y + px(3),
        bottom: y + height - px(3),
    }
}

fn action_rect(width: i32, y: i32, height: i32) -> RECT {
    RECT {
        left: width - px(ACTION_WIDTH),
        right: width - px(14),
        top: y + (height - px(30)) / 2,
        bottom: y + (height + px(30)) / 2,
    }
}

unsafe fn icon_tile(dc: HDC, icon: &str, x: i32, cy: i32, size: i32, bg: u32, color: u32) {
    let half = px(size) / 2;
    round(
        dc,
        RECT {
            left: x,
            top: cy - half,
            right: x + half * 2,
            bottom: cy + half,
        },
        theme::mix(bg, color, if dark(bg) { 51 } else { 32 }),
        px(8),
    );
    draw_text(
        dc,
        icon,
        x,
        cy - half,
        x + half * 2,
        half * 2,
        color,
        DT_CENTER,
    );
}
fn hit(p: &Pop, x: i32, y: i32, width: i32) -> i32 {
    let mut pos = px(8);
    if y < pos || x < 0 || x >= width {
        return 0;
    }
    for r in &p.items {
        pos += r.height();
        if y < pos {
            if p.page == MANAGER && r.id == 920 {
                let b = switcher_rect(width, pos - r.height(), r.height());
                return if (b.left..b.right).contains(&x) && (b.top..b.bottom).contains(&y) {
                    920
                } else {
                    0
                };
            }
            if p.page == MANAGER && r.id >= NOTE && x >= width - px(ACTION_WIDTH) {
                let b = action_rect(width, pos - r.height(), r.height());
                if x >= b.right || !(b.top..b.bottom).contains(&y) {
                    return 0;
                }
            }
            if p.page == MANAGER && r.id == BATCH_MOVE {
                if x >= width - px(BATCH_WIDTH) && x < width - px(13) {
                    return if p.can_batch { BATCH_MOVE } else { 0 };
                }
                for (i, (l, r, index)) in filter_tabs(width, p.groups.len(), p.group_filter)
                    .into_iter()
                    .enumerate()
                {
                    if x >= l && x < r {
                        return if index == usize::MAX {
                            FILTER_MORE
                        } else {
                            FILTER_ALL + i as i32
                        };
                    }
                }
                return 0;
            }
            if r.id == -5 {
                return 170 + ((x - px(8)) * 5 / (width - px(16))).clamp(0, 4);
            }
            if r.id == -3 && p.has_query && x >= width - px(45) && x < width - px(14) {
                return CLEAR_SEARCH;
            }
            if r.id == MANAGER_FOOTER && p.targets.len() > p.limit {
                if p.offset > 0 && x >= width - px(81) && x < width - px(49) {
                    return PREVIOUS_PAGE;
                }
                if p.offset + p.limit < p.targets.len() && x >= width - px(46) && x < width - px(14)
                {
                    return NEXT_PAGE;
                }
            }
            return if p.enabled(r.id) { r.id.max(0) } else { 0 };
        }
    }
    0
}
const SWATCH_NAMES: [&str; 5] = ["麦芽黄", "薄荷绿", "晴空蓝", "浅藤紫", "夜海"];

fn workspace_tone(tone: u8, night: bool) -> Option<u32> {
    const DAY: [u32; 6] = [0xb43845, 0x946014, 0x1d7754, 0x08748a, 0x4266b1, 0x8748a2];
    const NIGHT: [u32; 6] = [0xff9299, 0xf3bf6a, 0x7ad9a9, 0x74d4e6, 0x9fb8ff, 0xe1aafa];
    let palette = if night { NIGHT } else { DAY };
    palette.get(usize::from(tone.checked_sub(1)?)).copied()
}

fn swatch_label(selected: i32, checked: usize) -> &'static str {
    let index = if (170..=174).contains(&selected) {
        (selected - 170) as usize
    } else {
        checked
    };
    SWATCH_NAMES.get(index).copied().unwrap_or("自定义")
}

// Keep the surface opaque even for notes with an image or a translucent background.
fn field_color(bg: u32) -> u32 {
    if dark(bg) {
        0x292b36
    } else {
        0xf5f6fa
    }
}
// Keep accents readable on both the menu and its strongest hover tint.
// This runs once when opening a menu, never in the resident paint loop.
fn luminance(color: u32) -> f32 {
    let channel = |shift: u32| {
        let v = ((color >> shift) & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    channel(16) * 0.2126 + channel(8) * 0.7152 + channel(0) * 0.0722
}

fn legible(bg: u32, text: u32) -> bool {
    let paper = luminance(bg) + 0.05;
    let ink = luminance(text) + 0.05;
    paper.max(ink) >= 4.5 * paper.min(ink)
}

fn menu_palette(source: Option<(u32, u32, u32)>) -> (u32, u32, u32) {
    let (base, _, accent) = source.unwrap_or((0xfefeff, 0x1c2030, 0x5532bf));
    let (bg, fg) = if dark(base) {
        (theme::mix(0x1b202d, base, 42), 0xf1f4fb)
    } else {
        (theme::mix(0xfefeff, base, 26), 0x1c2030)
    };
    for t in [0, 32, 64, 96, 128, 160, 192, 224] {
        let link = theme::mix(accent, fg, t);
        if legible(bg, link) && legible(theme::mix(bg, link, 46), link) {
            return (bg, fg, link);
        }
    }
    (bg, fg, fg)
}

unsafe fn paint_popup(p: &Pop) {
    let mut ps = zeroed();
    let dc = BeginPaint(p.h, &mut ps);
    let r = rect(p.h);
    let w = r.right;
    let (bg, fg, accent) = p.palette;
    let night = dark(bg);
    let muted = theme::mix(bg, fg, 184);
    let danger_ink = if night { 0xff999e } else { 0xb72b40 };
    let checked = p.checked;
    let md = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w, r.bottom);
    let prior = SelectObject(md, bmp);
    fill(md, r, bg);
    SetBkMode(md, 1);
    let f = ui_font(15, ANTIALIASED_QUALITY as u32);
    let strong = ui_weight(15, 700, ANTIALIASED_QUALITY as u32);
    let title = ui_weight(18, 700, ANTIALIASED_QUALITY as u32);
    let small = ui_font(12, ANTIALIASED_QUALITY as u32);
    let icons = glyph(16);
    let old = SelectObject(md, f);
    let mut y = px(8);
    for a in &p.items {
        let height = a.height();
        if a.id == -2 {
            fill(
                md,
                RECT {
                    left: px(14),
                    top: y + height / 2,
                    right: w - px(14),
                    bottom: y + height / 2 + 1,
                },
                theme::mix(bg, fg, 34),
            );
        } else if a.id == -5 {
            for i in 0..5 {
                let x = px(8) + (w - px(16)) * (2 * i + 1) / 10;
                let cy = y + height / 2;
                let c = QUICK[i as usize];
                let disk = |d: i32, c| {
                    round(
                        md,
                        RECT {
                            left: x - d,
                            right: x + d,
                            top: cy - d,
                            bottom: cy + d,
                        },
                        c,
                        d,
                    )
                };
                if p.selected == 170 + i || checked == i as usize {
                    disk(px(16), if p.selected == 170 + i { fg } else { accent });
                    disk(px(14), bg);
                }
                if dark(c) == night {
                    disk(px(12) + 1, theme::mix(bg, fg, if night { 98 } else { 50 }));
                }
                disk(px(12), c);
                if checked == i as usize {
                    SelectObject(md, icons);
                    draw_text(
                        md,
                        "\u{e73e}",
                        x - px(11),
                        y,
                        x + px(11),
                        height,
                        ink(c),
                        DT_CENTER,
                    );
                }
            }
        } else if a.id == -3 {
            let field = RECT {
                left: px(14),
                right: w - px(14),
                top: y + px(2),
                bottom: y + px(39),
            };
            round(md, field, theme::mix(bg, accent, 125), px(8));
            round(
                md,
                RECT {
                    left: field.left + 1,
                    right: field.right - 1,
                    top: field.top + 1,
                    bottom: field.bottom - 1,
                },
                field_color(bg),
                px(8) - 1,
            );
            SelectObject(md, icons);
            draw_text(
                md,
                "\u{e721}",
                px(16),
                field.top,
                px(40),
                field.bottom - field.top,
                muted,
                DT_CENTER,
            );
            if p.has_query {
                draw_text(
                    md,
                    "\u{e711}",
                    w - px(45),
                    field.top,
                    w - px(14),
                    field.bottom - field.top,
                    if p.selected == CLEAR_SEARCH {
                        accent
                    } else {
                        muted
                    },
                    DT_CENTER,
                );
            }
        } else if p.page == MANAGER && a.id == 920 {
            SelectObject(md, title);
            draw_text(md, "便签管理", px(16), y, px(102), height, fg, 0);
            SelectObject(md, small);
            draw_text(md, &a.hint, px(102), y, w - px(151), height, muted, 0);
            let button = switcher_rect(w, y, height);
            if p.selected == 920 {
                round(md, button, theme::mix(bg, accent, 27), px(8));
            }
            SelectObject(md, icons);
            draw_text(
                md,
                "\u{e76c}",
                w - px(34),
                y,
                w - px(13),
                height,
                accent,
                DT_CENTER,
            );
            SelectObject(md, small);
            draw_text(
                md,
                &a.name,
                button.left,
                y,
                w - px(36),
                height,
                accent,
                DT_RIGHT,
            );
        } else if p.page == MANAGER && a.id == BATCH_MOVE {
            let line = y + height - 1;
            fill(
                md,
                RECT {
                    left: px(14),
                    right: w - px(14),
                    top: line,
                    bottom: line + 1,
                },
                theme::mix(bg, fg, 36),
            );
            let tabs = filter_tabs(w, p.groups.len(), p.group_filter);
            for (i, (left, right, index)) in tabs.into_iter().enumerate() {
                let on = index == p.group_filter;
                let label = match index {
                    0 => "全部",
                    usize::MAX => "›",
                    _ => workspace::label(&p.groups[index - 1]),
                };
                let hovered = p.selected
                    == if index == usize::MAX {
                        FILTER_MORE
                    } else {
                        FILTER_ALL + i as i32
                    };
                SelectObject(
                    md,
                    if on {
                        strong
                    } else if label.chars().count() > 3 {
                        small
                    } else {
                        f
                    },
                );
                draw_text(
                    md,
                    label,
                    left + px(2),
                    y - px(2),
                    right - px(2),
                    height,
                    if on || hovered { accent } else { fg },
                    DT_CENTER,
                );
                if on {
                    round(
                        md,
                        RECT {
                            left: left + px(4),
                            right: right - px(4),
                            top: line - px(2),
                            bottom: line + 1,
                        },
                        accent,
                        px(1),
                    );
                }
            }
            let left = w - px(BATCH_WIDTH);
            let top = y + (height - px(29)) / 2 - px(2);
            if p.can_batch {
                round(
                    md,
                    RECT {
                        left,
                        top,
                        right: w - px(13),
                        bottom: top + px(29),
                    },
                    theme::mix(bg, accent, if p.selected == BATCH_MOVE { 46 } else { 26 }),
                    px(7),
                );
            }
            SelectObject(md, small);
            let label = if p.can_batch {
                format!("移动全部 {}", a.hint)
            } else if p.has_query {
                "无匹配结果".into()
            } else {
                "搜索后可移动".into()
            };
            draw_text(
                md,
                &label,
                left,
                y - px(2),
                w - px(13),
                height,
                if p.can_batch { accent } else { muted },
                DT_CENTER,
            );
        } else if a.id >= NOTE {
            let active = p.selected == a.id;
            let shown = a.hint == "已显示";
            if active {
                round(
                    md,
                    RECT {
                        left: px(7),
                        top: y + 1,
                        right: w - px(7),
                        bottom: y + height - 1,
                    },
                    theme::mix(bg, accent, if night { 40 } else { 19 }),
                    px(9),
                );
            }
            if !active {
                fill(
                    md,
                    RECT {
                        left: px(57),
                        top: y + height - 1,
                        right: w - px(14),
                        bottom: y + height,
                    },
                    theme::mix(bg, fg, 23),
                );
            }
            let tone = workspace_tone(a.tone, night).unwrap_or(muted);
            SelectObject(md, icons);
            icon_tile(md, a.icon, px(15), y + height / 2, 33, bg, tone);
            let action = action_rect(w, y, height);
            let left = px(58);
            let right = action.left - px(9);
            let single = a.detail.is_empty();
            SelectObject(md, strong);
            draw_text(
                md,
                &a.name,
                left,
                y + if single { 0 } else { px(6) },
                right,
                if single { height } else { px(24) },
                if shown { fg } else { muted },
                0,
            );
            SelectObject(md, small);
            if !single {
                draw_text(md, &a.detail, left, y + px(29), right, px(21), muted, 0);
            }
            round(
                md,
                action,
                theme::mix(
                    bg,
                    if shown { fg } else { accent },
                    if shown { 15 } else { 30 },
                ),
                px(7),
            );
            let color = if shown { muted } else { accent };
            SelectObject(md, icons);
            draw_text(
                md,
                if shown { "\u{e7b3}" } else { "\u{ed1a}" },
                action.left + px(4),
                y,
                action.left + px(26),
                height,
                color,
                DT_CENTER,
            );
            SelectObject(md, small);
            draw_text(
                md,
                if shown { "隐藏" } else { "显示" },
                action.left + px(26),
                y,
                action.right - px(5),
                height,
                color,
                DT_CENTER,
            );
        } else if a.id == MANAGER_EMPTY {
            SelectObject(md, f);
            let single = a.detail.is_empty();
            draw_text(
                md,
                &a.name,
                px(14),
                y + if single { 0 } else { px(9) },
                w - px(14),
                if single { height } else { px(26) },
                fg,
                DT_CENTER,
            );
            SelectObject(md, small);
            draw_text(
                md,
                &a.detail,
                px(14),
                y + px(36),
                w - px(14),
                px(18),
                muted,
                DT_CENTER,
            );
        } else if a.id == MANAGER_FOOTER {
            SelectObject(md, small);
            draw_text(md, &a.name, px(14), y, w - px(90), height, muted, 0);
            if p.targets.len() > p.limit {
                SelectObject(md, icons);
                for (id, glyph, left, right, enabled) in [
                    (PREVIOUS_PAGE, "\u{e76b}", 81, 49, p.offset > 0),
                    (
                        NEXT_PAGE,
                        "\u{e76c}",
                        46,
                        14,
                        p.offset + p.limit < p.targets.len(),
                    ),
                ] {
                    let color = if enabled { fg } else { theme::mix(bg, fg, 80) };
                    let bounds = RECT {
                        left: w - px(left),
                        right: w - px(right),
                        top: y + px(4),
                        bottom: y + height - px(4),
                    };
                    if p.selected == id {
                        round(md, bounds, theme::mix(bg, accent, 30), px(6));
                    }
                    draw_text(
                        md,
                        glyph,
                        bounds.left,
                        y,
                        bounds.right,
                        height,
                        color,
                        DT_CENTER,
                    );
                }
            }
        } else {
            let active = if let Some(drag) = p.drag.filter(|drag| drag.moved) {
                a.id == drag.source || a.id == drag.target
            } else {
                p.selected == a.id
            };
            let checked_hint = a.hint == "✓" && !matches!(a.id, 2 | 6);
            let current = checked_hint
                || (p.page == WORKSPACES
                    && (a.id == 925 || p.group(a.id).is_some())
                    && a.hint.contains('✓'));
            let danger = matches!(a.id, 905 | 25);
            let c = if !p.enabled(a.id) {
                muted
            } else if danger {
                danger_ink
            } else if active || current {
                accent
            } else {
                fg
            };
            if active || current {
                round(
                    md,
                    RECT {
                        left: px(6),
                        top: y + 1,
                        right: w - px(6),
                        bottom: y + height - 1,
                    },
                    theme::mix(
                        bg,
                        if danger { danger_ink } else { accent },
                        if active {
                            if night {
                                46
                            } else {
                                30
                            }
                        } else if night {
                            27
                        } else {
                            16
                        },
                    ),
                    px(8),
                );
            }
            SelectObject(md, icons);
            let icon_color = if p.enabled(a.id) {
                workspace_tone(a.tone, night).unwrap_or(c)
            } else {
                c
            };
            if let Some(group) = p
                .group(a.id)
                .filter(|_| matches!(p.page, WORKSPACES | ASSIGN))
            {
                let color = workspace_tone(group_tone(group, a.tone), night).unwrap_or(icon_color);
                icon_tile(md, a.icon, px(11), y + height / 2, 26, bg, color);
            } else {
                draw_text(md, a.icon, px(10), y, px(40), height, icon_color, DT_CENTER);
            }
            SelectObject(
                md,
                if a.id == -4 {
                    small
                } else if current || (p.page == WORKSPACES && matches!(a.id, 900 | 903)) {
                    strong
                } else {
                    f
                },
            );
            let end = if a.hint.is_empty() {
                w - px(12)
            } else if p.page == 8 {
                w - px(178)
            } else if p.page == WORKSPACES && matches!(a.id, 900 | 903) {
                w - px(135)
            } else if p.page == WORKSPACES && p.group(a.id).is_some() {
                w - px(100)
            } else if a.id == 901 || (p.page == MANAGER && a.id == -1) {
                w - px(115)
            } else {
                w - px(79)
            };
            draw_text(
                md,
                &a.name,
                px(44),
                y,
                end,
                height,
                if a.id == -4 { muted } else { c },
                DT_NOPREFIX,
            );
            SelectObject(md, small);
            if a.id == 2 || a.id == 6 {
                let on = a.hint == "✓";
                let cy = y + height / 2;
                let x = w - px(52);
                round(
                    md,
                    RECT {
                        left: x,
                        top: cy - px(10),
                        right: x + px(36),
                        bottom: cy + px(10),
                    },
                    if on { accent } else { theme::mix(bg, fg, 42) },
                    px(10),
                );
                let cx = x + px(if on { 26 } else { 10 });
                round(
                    md,
                    RECT {
                        left: cx - px(8),
                        right: cx + px(8),
                        top: cy - px(8),
                        bottom: cy + px(8),
                    },
                    if on { ink(accent) } else { muted },
                    px(8),
                );
            } else if checked_hint {
                SelectObject(md, icons);
                draw_text(
                    md,
                    "\u{e73e}",
                    w - px(52),
                    y,
                    w - px(16),
                    height,
                    accent,
                    DT_CENTER,
                );
            } else {
                let hint = if a.id == -4 && p.page == 0 {
                    swatch_label(p.selected, checked)
                } else {
                    &a.hint
                };
                draw_text(
                    md,
                    hint,
                    if a.id == -4 { w - px(88) } else { end },
                    y,
                    w - px(15),
                    height,
                    if current { accent } else { muted },
                    DT_RIGHT,
                );
            }
            if let Some(drag) = p.drag.filter(|drag| drag.moved && drag.target == a.id) {
                let edge = if drag.target < drag.source {
                    y
                } else {
                    y + height - px(2)
                };
                fill(
                    md,
                    RECT {
                        left: px(11),
                        top: edge,
                        right: w - px(11),
                        bottom: edge + px(2),
                    },
                    accent,
                );
            }
        }
        y += height;
    }
    BitBlt(dc, 0, 0, w, r.bottom, md, 0, 0, SRCCOPY);
    SelectObject(md, old);
    SelectObject(md, prior);
    for obj in [f, strong, title, small, icons, bmp] {
        DeleteObject(obj);
    }
    DeleteDC(md);
    EndPaint(p.h, &ps);
}
pub unsafe fn keys(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let Some(p) = current() else {
        return false;
    };
    if msg.hwnd != p.h && msg.hwnd != p.search {
        return false;
    }
    let _scale = display::window(p.h);
    if p.page == WORKSPACES {
        let key = msg.wParam;
        if key == 0x5d || (key == 0x79 && GetKeyState(16) < 0) {
            open_workspace_options(&p, p.selected);
            return true;
        }
        let digit = match key {
            0x30..=0x39 => Some(key - 0x30),
            0x60..=0x69 => Some(key - 0x60),
            _ => None,
        };
        if let Some(digit) = digit.filter(|_| GetKeyState(17) >= 0 && GetKeyState(18) >= 0) {
            let id = match digit {
                0 => 925,
                9 => 929,
                _ => GROUP + digit as i32 - 1,
            };
            if p.items.iter().any(|item| item.id == id) {
                invoke(&p, id, false);
                return true;
            }
            return false;
        }
    }
    let mut ids = vec![];
    for r in &p.items {
        if r.id > 0 && p.enabled(r.id) {
            ids.push(r.id);
        }
        if r.id == -5 {
            ids.extend(170..175);
        }
    }
    let pos = ids.iter().position(|i| *i == p.selected);
    match msg.wParam {
        9 if p.page == MANAGER && GetKeyState(17) < 0 => {
            let n = p.groups.len() + 1;
            if msg.lParam & (1 << 30) == 0 {
                filter_group(
                    &p,
                    (p.group_filter + if GetKeyState(16) < 0 { n - 1 } else { 1 }) % n,
                );
            }
        }
        27 if p.page == MANAGER && p.has_query => {
            SetWindowTextW(p.search, w!(""));
        }
        27 if p.page == MANAGER && p.group_filter != 0 => filter_group(&p, 0),
        27 if p.workspace_options.is_some() => invoke(&p, GROUP_BACK, false),
        27 => close(),
        70 if p.page == MANAGER && GetKeyState(17) < 0 => {
            SetFocus(p.search);
            SendMessageW(p.search, 0xb1, 0, -1);
        }
        13 => invoke(
            &p,
            if p.selected == 0 && p.page == MANAGER {
                NOTE
            } else {
                p.selected
            },
            p.page == MANAGER && GetKeyState(16) < 0,
        ),
        33 | 34 if p.page == MANAGER => filter(
            false,
            if msg.wParam == 33 {
                -(p.limit as i32)
            } else {
                p.limit as i32
            },
        ),
        37 | 39 if (170..=174).contains(&p.selected) => {
            let step = if msg.wParam == 37 { 4 } else { 1 };
            CURRENT.with_borrow_mut(|v| {
                if let Some(menu) = v {
                    menu.selected = 170 + (p.selected - 170 + step) % 5;
                }
            });
            InvalidateRect(p.h, null(), 0);
        }
        38 | 40 if !ids.is_empty() => {
            let n = ids.len();
            let i = if msg.wParam == 40 && p.page == MANAGER && pos.is_none() {
                ids.iter().position(|&id| id == NOTE).unwrap_or(0)
            } else if msg.wParam == 38 {
                (pos.unwrap_or(0) + n - 1) % n
            } else {
                pos.map_or(0, |i| (i + 1) % n)
            };
            CURRENT.with_borrow_mut(|v| {
                if let Some(p) = v {
                    p.selected = ids[i];
                }
            });
            InvalidateRect(p.h, null(), 0);
        }
        _ => return false,
    }
    true
}
unsafe fn finish_group_drag(p: &Pop, drag: GroupDrag, pt: POINT, id: i32) {
    CURRENT.with_borrow_mut(|menu| {
        if let Some(menu) = menu {
            menu.drag = None;
        }
    });
    if GetCapture() == p.h {
        ReleaseCapture();
    }
    InvalidateRect(p.h, null(), 0);
    if !drag.moved(pt) {
        if id == drag.source {
            invoke(p, id, false);
        }
        return;
    }
    let Some(target) = p.drop_target(drag.source, id) else {
        return;
    };
    let Some(source) = p.group(drag.source) else {
        return;
    };
    let change = workspace::Change::Reorder(source.to_owned(), target.to_owned());
    if let Err(error) = workspace::apply(change) {
        close();
        warn(error);
        return;
    }
    open_at(p.owner, WORKSPACES, popup_origin(p.h), p.offset);
}

unsafe extern "system" fn proc_popup(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let _scale = display::window(h);
    if let Some(p) = current().filter(|p| p.h == h) {
        match m {
            WM_CTLCOLOREDIT if l as HWND == p.search && !p.field_brush.is_null() => {
                SetTextColor(w as HDC, rgb(p.palette.1));
                SetBkColor(w as HDC, rgb(field_color(p.palette.0)));
                return p.field_brush as isize;
            }
            WM_PAINT => {
                paint_popup(&p);
                return 0;
            }
            WM_ACTIVATE if w & 65535 == 0 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
                return 0;
            }
            WM_CLOSE => {
                close();
                return 0;
            }
            WM_KEYDOWN if p.page == WORKSPACES || p.workspace_options.is_some() => {
                let msg = MSG {
                    hwnd: h,
                    message: m,
                    wParam: w,
                    lParam: l,
                    ..zeroed()
                };
                if keys(&msg) {
                    return 0;
                }
            }
            WM_CONTEXTMENU if p.page == WORKSPACES => {
                let id = if l == -1 {
                    p.selected
                } else {
                    let mut pt = POINT {
                        x: l as i16 as i32,
                        y: (l >> 16) as i16 as i32,
                    };
                    ScreenToClient(h, &mut pt);
                    hit(&p, pt.x, pt.y, rect(h).right)
                };
                open_workspace_options(&p, id);
                return 0;
            }
            WM_RBUTTONUP if p.page == WORKSPACES => {
                let id = hit(&p, l as i16 as i32, (l >> 16) as i16 as i32, rect(h).right);
                open_workspace_options(&p, id);
                return 0;
            }
            WM_RBUTTONUP if p.page == MANAGER => {
                let id = hit(&p, l as i16 as i32, (l >> 16) as i16 as i32, rect(h).right);
                if id >= NOTE {
                    if let Some(a) = p.target(id) {
                        let mut pt = zeroed();
                        GetCursorPos(&mut pt);
                        open(a, ASSIGN, pt);
                    }
                }
                return 0;
            }
            WM_LBUTTONDOWN if p.page == WORKSPACES => {
                let pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                let id = hit(&p, pt.x, pt.y, rect(h).right);
                let drag = p.group(id).map(|_| GroupDrag {
                    source: id,
                    origin: pt,
                    moved: false,
                    target: 0,
                });
                CURRENT.with_borrow_mut(|menu| {
                    if let Some(menu) = menu {
                        menu.drag = drag;
                        menu.ignore_up = false;
                    }
                });
                if drag.is_some() && GetCapture() != h {
                    SetCapture(h);
                }
                return 0;
            }
            WM_CAPTURECHANGED | WM_CANCELMODE if p.drag.is_some() => {
                CURRENT.with_borrow_mut(|menu| {
                    if let Some(menu) = menu {
                        menu.drag = None;
                        menu.ignore_up = true;
                    }
                });
                if m == WM_CANCELMODE && GetCapture() == h {
                    ReleaseCapture();
                }
                InvalidateRect(h, null(), 0);
                return 0;
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let x = l as i16 as i32;
                let y = (l >> 16) as i16 as i32;
                let width = rect(h).right;
                let id = hit(&p, x, y, width);
                if m == WM_MOUSEMOVE {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
                    let mut tr: TRACKMOUSEEVENT = zeroed();
                    tr.cbSize = size_of::<TRACKMOUSEEVENT>() as u32;
                    tr.dwFlags = TME_LEAVE;
                    tr.hwndTrack = h;
                    TrackMouseEvent(&mut tr);
                }
                if m == WM_LBUTTONUP {
                    if let Some(drag) = p.drag {
                        finish_group_drag(&p, drag, POINT { x, y }, id);
                        return 0;
                    }
                    if p.ignore_up {
                        CURRENT.with_borrow_mut(|menu| {
                            if let Some(menu) = menu {
                                menu.ignore_up = false;
                            }
                        });
                        return 0;
                    }
                    let toggle = p.page == MANAGER
                        && id >= NOTE
                        && x >= width - px(ACTION_WIDTH)
                        && x < width - px(14);
                    invoke(&p, id, toggle);
                } else if let Some(mut drag) = p.drag {
                    let moved = drag.moved(POINT { x, y });
                    let target = if moved && p.drop_target(drag.source, id).is_some() {
                        id
                    } else {
                        0
                    };
                    if drag.target != target || drag.moved != moved {
                        drag.moved = moved;
                        drag.target = target;
                        CURRENT.with_borrow_mut(|menu| {
                            if let Some(menu) = menu {
                                menu.drag = Some(drag);
                            }
                        });
                        InvalidateRect(h, null(), 0);
                    }
                } else if id != p.selected {
                    CURRENT.with_borrow_mut(|v| {
                        if let Some(p) = v {
                            p.selected = id;
                        }
                    });
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            0x2a3 if p.selected != 0 => {
                CURRENT.with_borrow_mut(|v| {
                    if let Some(menu) = v {
                        menu.selected = 0;
                    }
                });
                InvalidateRect(h, null(), 0);
                return 0;
            }
            WM_COMMAND if p.page == MANAGER && l as HWND == p.search && w >> 16 == 0x300 => {
                filter(true, 0);
                return 0;
            }
            WM_MOUSEWHEEL if p.page == MANAGER && p.targets.len() > p.limit => {
                let step = p.limit as i32;
                let direction = i32::from((w >> 16) as i16).signum();
                filter(false, -step * direction);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(h, m, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manager_search_matches_title_and_body_and_previews_the_match() {
        assert_eq!(
            match_note(
                "Project Alpha",
                "Overview\n中文段落\nA Deadline",
                &["alpha", "deadline"],
                false
            ),
            Some(("Project Alpha".into(), "A Deadline".into()))
        );
        assert!(match_note("Project Alpha", "中文段落", &["alpha", "missing"], false).is_none());
        assert_eq!(
            match_note("轻笺", "\n# 第一行\r\n第二行📚", &["第二行"], true),
            Some(("第一行".into(), "第二行📚".into()))
        );
    }
    #[test]
    fn group_filter_pages_do_not_overlap_the_batch_action() {
        for scale in [96, 120, 144, 168, 192] {
            let _scale = display::enter(scale);
            for n in 0..=32 {
                for choice in 0..=n {
                    let w = px(384);
                    let tabs = filter_tabs(w, n, choice);
                    assert_eq!(tabs[0].2, 0);
                    assert!(tabs.iter().any(|t| t.2 == choice));
                    assert!(tabs.iter().all(|&(l, r, i)| l < r
                        && r < w - px(BATCH_WIDTH)
                        && (i <= n || i == usize::MAX)));
                    assert_eq!(tabs.last().unwrap().2 == usize::MAX, n > 3);
                    assert!(tabs.windows(2).all(|pair| pair[0].1 <= pair[1].0));
                }
            }
        }
    }
    #[test]
    fn automatic_group_colors_respect_explicit_choices() {
        assert_eq!(group_tone("开发", 0), 5);
        for tone in 1..=6 {
            assert_eq!(group_tone("开发", tone), tone);
            assert!(!dark(workspace_tone(tone, true).unwrap()));
            assert!(dark(workspace_tone(tone, false).unwrap()));
        }
    }
    #[test]
    fn swatch_status() {
        assert_eq!(swatch_label(0, 4), "夜海");
        assert_eq!(swatch_label(171, 4), "薄荷绿");
        assert_eq!(swatch_label(0, 99), "自定义");
    }
    #[test]
    fn menu_accent_survives_extreme_custom_colors() {
        for base in [0, 0xffffff, 0x8e8e8e, 0x8f8f8f, 0xff0077, 0x008877] {
            for accent in [
                base, 0, 0xffffff, 0xff00ff, 0xffff00, 0x555555, 0xaaaaaa, 0x1122ff,
            ] {
                let (bg, fg, link) = menu_palette(Some((base, base, accent)));
                assert!(legible(bg, fg));
                assert!(legible(bg, link) && legible(theme::mix(bg, link, 46), link));
                assert!(legible(bg, theme::mix(bg, fg, 184)));
            }
        }
    }
    #[test]
    fn menus_follow_owner() {
        for base in QUICK {
            let (bg, fg, accent) = menu_palette(Some((base, ink(base), ink(base))));
            assert_eq!(dark(bg), dark(base));
            assert_ne!(dark(bg), dark(fg));
            assert_ne!(dark(field_color(bg)), dark(fg));
            assert_ne!(dark(bg), dark(accent));
        }
        assert!(!dark(menu_palette(None).0));
    }
}
