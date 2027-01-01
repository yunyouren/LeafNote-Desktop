//! Groups travel with the note, including exports and recovery snapshots.
//! Mark the members of the selected workspace in the same atomic write.
use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Badge {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    #[serde(skip_serializing_if = "Badge::is_auto")]
    pub color: u8,
    #[serde(skip_serializing_if = "Badge::is_auto")]
    pub icon: u8,
}

impl Badge {
    fn is_auto(value: &u8) -> bool {
        *value == 0
    }

    fn normalized(self) -> Self {
        Self {
            color: if self.color <= 6 { self.color } else { 0 },
            icon: if self.icon <= 6 { self.icon } else { 0 },
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(super) struct GroupMeta {
    #[serde(flatten)]
    badge: Badge,
    #[serde(skip_serializing_if = "Option::is_none")]
    order: Option<usize>,
}

impl GroupMeta {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn normalized(self) -> Self {
        Self {
            badge: self.badge.normalized(),
            ..self
        }
    }
}

// The inner None represents “all notes”. The outer None means no prior selection.
thread_local! { static PREVIOUS: RefCell<Option<Option<String>>> = const { RefCell::new(None) }; }

pub fn icon(group: &str) -> &'static str {
    let text = group.to_lowercase();
    if text.contains("工作")
        || text.contains("项目")
        || text.contains("任务")
        || text.contains("开发")
    {
        "\u{e821}"
    } else if text.contains("读") || text.contains("书") || text.contains("论文") {
        "\u{e8a1}"
    } else if text.contains("学") || text.contains("课程") {
        "\u{e7be}"
    } else if text.contains("生活") || text.contains("家") {
        "\u{e80f}"
    } else if group.is_empty() {
        "\u{e8a5}"
    } else {
        "\u{e8b7}"
    }
}

pub fn previous() -> Option<Option<String>> {
    PREVIOUS.with_borrow(Clone::clone)
}

pub fn prune_previous() {
    PREVIOUS.with_borrow_mut(|previous| {
        if previous.as_ref().is_some_and(|group| {
            *group == current()
                || group.as_ref().is_some_and(|name| {
                    !V.with_borrow(|views| views.iter().any(|v| v.n.group == *name))
                })
        }) {
            *previous = None;
        }
    });
}

pub fn label(group: &str) -> &str {
    if group.is_empty() {
        "未分组"
    } else {
        group
    }
}

pub fn valid(name: &str) -> bool {
    name == name.trim()
        && name.chars().count() <= 24
        && !name.chars().any(char::is_control)
        && !matches!(name, "全部便签" | "未分组")
}

pub fn current() -> Option<String> {
    V.with_borrow(|views| {
        views
            .iter()
            .find(|v| v.n.in_workspace)
            .map(|v| v.n.group.clone())
    })
}

pub(super) fn meta(group: &str) -> Option<GroupMeta> {
    V.with_borrow(|views| {
        views
            .iter()
            .find(|v| v.n.group == group)
            .map(|v| v.n.group_meta)
    })
}

pub(super) fn inherit(note: &mut Note) {
    note.group_meta = meta(&note.group).unwrap_or_else(|| note.group_meta.normalized());
}

pub fn badge(group: &str) -> Badge {
    meta(group).unwrap_or_default().badge
}

#[derive(Default)]
struct Group {
    count: usize,
    meta: GroupMeta,
}

fn collect<'a>(notes: impl Iterator<Item = &'a Note>) -> BTreeMap<&'a str, Group> {
    let mut groups: BTreeMap<&str, Group> = BTreeMap::new();
    for n in notes {
        let entry = groups.entry(&n.group).or_default();
        entry.count += 1;
        // For separately restored or merged data, use the first explicit copy.
        if entry.meta.is_default() {
            entry.meta = n.group_meta.normalized();
        }
    }
    groups
}

fn sorted_groups<'a>(notes: impl Iterator<Item = &'a Note>) -> Vec<(&'a str, Group)> {
    let mut groups: Vec<_> = collect(notes).into_iter().collect();
    groups.sort_by_key(|(_, g)| (!g.meta.badge.favorite, g.meta.order.is_none(), g.meta.order));
    groups
}

pub fn ordered() -> Vec<(String, usize)> {
    V.with_borrow(|views| {
        sorted_groups(views.iter().map(|v| &v.n))
            .into_iter()
            .map(|(name, g)| (name.to_owned(), g.count))
            .collect()
    })
}

fn adjacent(groups: &[(&str, Group)], group: &str) -> (Option<String>, Option<String>) {
    let Some(index) = groups.iter().position(|(name, _)| *name == group) else {
        return (None, None);
    };
    let neighbor = |i: usize| {
        groups
            .get(i)
            .filter(|(_, entry)| entry.meta.badge.favorite == groups[index].1.meta.badge.favorite)
            .map(|(name, _)| (*name).to_owned())
    };
    (index.checked_sub(1).and_then(neighbor), neighbor(index + 1))
}

pub fn neighbors(group: &str) -> (Option<String>, Option<String>) {
    V.with_borrow(|views| adjacent(&sorted_groups(views.iter().map(|v| &v.n)), group))
}

fn mark(notes: &mut [Note], active: Option<&str>) {
    for n in notes {
        n.in_workspace = Some(n.group.as_str()) == active;
    }
}

pub fn startup(notes: &mut [Note]) -> bool {
    let settings: BTreeMap<_, _> = collect(notes.iter())
        .into_iter()
        .map(|(name, group)| (name.to_owned(), group.meta))
        .collect();
    for n in notes.iter_mut() {
        n.group_meta = settings[&n.group];
    }
    // Inconsistent markers from an externally merged backup must never hide all notes.
    let Some(first) = notes.iter().find(|n| n.in_workspace) else {
        return false;
    };
    if notes
        .iter()
        .any(|n| n.in_workspace && n.group != first.group)
    {
        mark(notes, None);
        return false;
    }
    let group = first.group.clone();
    mark(notes, Some(&group));
    true
}

pub unsafe fn show(h: HWND, visible: bool) {
    if (IsWindowVisible(h) != 0) != visible {
        let _scale = display::window(h);
        ShowWindow(h, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        if visible {
            mode(h);
        }
    }
}

pub unsafe fn reveal() {
    let scoped = current().is_some();
    for h in handles() {
        show(h, !scoped || with(h, |v| v.n.in_workspace));
    }
}

pub enum Change {
    Switch(Option<String>),
    Move(HWND, String),
    Rename(String, String),
    MoveMany(Vec<HWND>, String),
    Customize(String, Badge),
    Reorder(String, String),
}

fn plan_move(
    notes: &mut [Note],
    windows: &[HWND],
    list: &[HWND],
    group: &str,
    active: &mut Option<String>,
) -> Result<(), &'static str> {
    if !valid(group) {
        return Err("请输入最多 24 个字的组名，避免使用「未分组」和「全部便签」。");
    }
    let destination = notes
        .iter()
        .find(|n| n.group == group)
        .map_or_else(GroupMeta::default, |n| n.group_meta);
    let indices = list
        .iter()
        .map(|h| windows.iter().position(|a| a == h).ok_or("便签已关闭。"))
        .collect::<Result<Vec<_>, _>>()?;
    for index in indices {
        if notes[index].group != group {
            notes[index].group = group.to_owned();
            notes[index].group_meta = destination;
        }
    }
    if active
        .as_ref()
        .is_some_and(|g| !notes.iter().any(|n| n.group == *g))
    {
        *active = None;
    }
    Ok(())
}

fn reorder(notes: &mut [Note], from: &str, to: &str) -> Result<(), &'static str> {
    let groups = sorted_groups(notes.iter());
    let find = |name| groups.iter().position(|(group, _)| *group == name);
    let source = find(from).ok_or("工作区已不存在。")?;
    let target = find(to).ok_or("工作区已不存在。")?;
    if source == target {
        return Ok(());
    }
    let favorite = groups[source].1.meta.badge.favorite;
    if favorite != groups[target].1.meta.badge.favorite {
        return Err("请在同一收藏状态内调整顺序。");
    }
    let mut names: Vec<_> = groups.into_iter().map(|(name, _)| name).collect();
    let moved = names.remove(source);
    names.insert(target, moved);
    let ranks: BTreeMap<_, _> = names
        .into_iter()
        .enumerate()
        .map(|(rank, name)| (name.to_owned(), rank))
        .collect();
    for n in notes
        .iter_mut()
        .filter(|n| n.group_meta.badge.favorite == favorite)
    {
        n.group_meta.order = Some(ranks[&n.group]);
    }
    Ok(())
}

fn plan(notes: &mut [Note], windows: &[HWND], change: &Change) -> Result<(), &'static str> {
    let mut active = notes
        .iter()
        .find(|n| n.in_workspace)
        .map(|n| n.group.clone());
    match change {
        Change::Switch(target) => {
            if target
                .as_ref()
                .is_some_and(|g| !notes.iter().any(|n| n.group == *g))
            {
                return Err("工作区已不存在。");
            }
            active.clone_from(target);
        }
        Change::Move(h, group) => {
            plan_move(notes, windows, std::slice::from_ref(h), group, &mut active)?;
        }
        Change::MoveMany(list, group) => {
            if list.is_empty() {
                return Err("没有可移动的便签。");
            }
            plan_move(notes, windows, list, group, &mut active)?;
        }
        Change::Rename(old, group) => {
            if old.is_empty() || !notes.iter().any(|n| n.group == *old) {
                return Err("请选择已有分组。");
            }
            if group.is_empty() || !valid(group) {
                return Err("请输入有效的分组名称，最多 24 个字。");
            }
            if group != old && notes.iter().any(|n| n.group == *group) {
                return Err("分组名称已存在，请换一个名称。");
            }
            if active.as_ref() == Some(old) {
                active = Some(group.clone());
            }
            for n in notes.iter_mut().filter(|n| n.group == *old) {
                n.group.clone_from(group);
            }
        }
        Change::Customize(group, badge) => {
            let mut found = false;
            for n in notes.iter_mut().filter(|n| n.group == *group) {
                n.group_meta.badge = badge.normalized();
                found = true;
            }
            if !found {
                return Err("工作区已不存在。");
            }
        }
        Change::Reorder(from, to) => reorder(notes, from, to)?,
    }
    mark(notes, active.as_deref());
    Ok(())
}

pub unsafe fn apply(change: Change) -> Result<(), &'static str> {
    let moved = match &change {
        Change::Move(h, _) => std::slice::from_ref(h),
        Change::MoveMany(list, _) => list.as_slice(),
        _ => &[],
    };
    let switch = matches!(change, Change::Switch(_));
    let prior = current();
    let scoped = prior.is_some();
    if !save() {
        return Err("便签尚未保存，分组与工作区保持不变。");
    }
    let windows = handles();
    let mut notes = snapshot();
    plan(&mut notes, &windows, &change)?;
    storage::commit_settings(&path(), &notes).map_err(|_| "保存失败，分组与工作区保持不变。")?;
    V.with_borrow_mut(|views| {
        for (v, n) in views.iter_mut().zip(notes) {
            v.n.group = n.group;
            v.n.group_meta = n.group_meta;
            v.n.in_workspace = n.in_workspace;
        }
    });
    let active = current();
    match &change {
        Change::Switch(_) if prior != active => PREVIOUS.set(Some(prior)),
        Change::Rename(old, group) => PREVIOUS.with_borrow_mut(|previous| {
            if let Some(Some(name)) = previous {
                if name == old {
                    name.clone_from(group);
                }
            }
        }),
        _ => {}
    }
    prune_previous();
    if switch || (scoped && active.is_none()) {
        reveal();
    } else if scoped {
        for &h in moved {
            show(h, with(h, |v| v.n.in_workspace));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Note {
        serde_json::from_str(r#"{"x":10,"y":20,"width":320,"height":240,"text":"记录","top":true,"fold":false,"color":0,"alpha":255,"font":16}"#).unwrap()
    }
    #[test]
    fn legacy_notes_and_group_validation() {
        let n = sample();
        assert!(n.group.is_empty() && !n.in_workspace);
        assert!(!serde_json::to_string(&n).unwrap().contains("group"));
        for name in ["工作", "课题 A", "", "📚"] {
            assert!(valid(name));
        }
        for name in ["临时\n组", "未分组", "全部便签", " 工作", &"长".repeat(25)] {
            assert!(!valid(name));
        }
    }
    #[test]
    fn move_rename_and_last_member_fallback() {
        let mut notes = vec![sample(); 3];
        let h = [1usize as HWND, 2usize as HWND, 3usize as HWND];
        for &a in &h[..2] {
            plan(&mut notes, &h, &Change::Move(a, "研究".into())).unwrap();
        }
        plan(&mut notes, &h, &Change::Switch(Some("研究".into()))).unwrap();
        plan(
            &mut notes,
            &h,
            &Change::Rename("研究".into(), "实验".into()),
        )
        .unwrap();
        assert!(notes[..2]
            .iter()
            .all(|n| n.in_workspace && n.group == "实验" && n.text == "记录" && n.x == 10));
        assert!(!notes[2].in_workspace);
        for &a in &h[..2] {
            plan(&mut notes, &h, &Change::Move(a, String::new())).unwrap();
        }
        assert!(!startup(&mut notes));
        assert!(plan(&mut notes, &h, &Change::Switch(Some("实验".into()))).is_err());
    }
    #[test]
    fn batch_move_updates_all_members_and_keeps_order() {
        let mut notes = vec![sample(); 3];
        let h = [1usize as HWND, 2usize as HWND, 3usize as HWND];
        plan(
            &mut notes,
            &h,
            &Change::MoveMany(vec![h[0], h[2]], "项目".into()),
        )
        .unwrap();
        assert_eq!(notes[0].group, "项目");
        assert_eq!(notes[1].group, "");
        assert_eq!(notes[2].group, "项目");
        assert!(!notes.iter().any(|n| n.in_workspace));
        assert_eq!(icon("论文"), "\u{e8a1}");
        assert_eq!(label(""), "未分组");
    }

    #[test]
    fn mixed_imported_selection_falls_back_to_all() {
        let mut notes = vec![sample(); 2];
        notes[1].group = "其他".into();
        for n in &mut notes {
            n.in_workspace = true;
        }
        assert!(!startup(&mut notes));
        assert!(notes.iter().all(|n| !n.in_workspace));
    }

    #[test]
    fn badges_follow_groups_across_moves_renames_and_exports() {
        let mut notes = vec![sample(); 4];
        let h = [
            1usize as HWND,
            2usize as HWND,
            3usize as HWND,
            4usize as HWND,
        ];
        notes[0].group = "研究".into();
        notes[1].group = "研究".into();
        let badge = Badge {
            favorite: true,
            color: 4,
            icon: 3,
        };
        let ungrouped = Badge {
            color: 2,
            ..Badge::default()
        };
        plan(&mut notes, &h, &Change::Customize("研究".into(), badge)).unwrap();
        plan(&mut notes, &h, &Change::Customize(String::new(), ungrouped)).unwrap();
        assert!(notes[..2].iter().all(|n| n.group_meta.badge == badge));

        plan(
            &mut notes,
            &h,
            &Change::Rename("研究".into(), "实验".into()),
        )
        .unwrap();
        plan(&mut notes, &h, &Change::Move(h[0], String::new())).unwrap();
        plan(&mut notes, &h, &Change::Move(h[2], "实验".into())).unwrap();
        plan(&mut notes, &h, &Change::Move(h[3], "新组".into())).unwrap();
        assert_eq!(notes[0].group_meta.badge, ungrouped);
        assert!(notes[1..3]
            .iter()
            .all(|n| n.group == "实验" && n.group_meta.badge == badge));
        assert!(notes[3].group_meta.is_default());

        let export = serde_json::to_vec(&notes).unwrap();
        let mut loaded: Vec<Note> = serde_json::from_slice(&export).unwrap();
        assert!(!startup(&mut loaded));
        assert_eq!(serde_json::to_vec(&loaded).unwrap(), export);
        let encoded = serde_json::to_value(&loaded[1]).unwrap();
        assert_eq!(
            encoded["group_meta"],
            serde_json::json!({"favorite": true, "color": 4, "icon": 3})
        );
    }

    #[test]
    fn groups_sort_within_favorite_tiers_and_skip_empty_store() {
        let mut notes = vec![sample(); 6];
        for (note, group) in notes.iter_mut().zip(["B", "A", "B", "C", "Fav", ""]) {
            note.group = group.into();
        }
        let order = |notes: &[Note]| {
            sorted_groups(notes.iter())
                .into_iter()
                .map(|(name, group)| (name.to_owned(), group.count))
                .collect::<Vec<_>>()
        };
        assert!(order(&[]).is_empty());
        let favorite = Badge {
            favorite: true,
            ..Badge::default()
        };
        plan(&mut notes, &[], &Change::Customize("Fav".into(), favorite)).unwrap();
        let before = serde_json::to_vec(&notes).unwrap();
        assert!(plan(&mut notes, &[], &Change::Reorder("B".into(), "Fav".into())).is_err());
        assert!(plan(
            &mut notes,
            &[],
            &Change::Reorder("B".into(), "Missing".into())
        )
        .is_err());
        assert_eq!(serde_json::to_vec(&notes).unwrap(), before);

        plan(&mut notes, &[], &Change::Reorder("C".into(), "A".into())).unwrap();
        plan(&mut notes, &[], &Change::Reorder(String::new(), "B".into())).unwrap();
        assert_eq!(
            order(&notes),
            [
                ("Fav".into(), 1),
                ("C".into(), 1),
                ("A".into(), 1),
                ("B".into(), 2),
                ("".into(), 1)
            ]
        );
        let groups = sorted_groups(notes.iter());
        assert_eq!(adjacent(&groups, "Fav"), (None, None));
        assert_eq!(adjacent(&groups, "C"), (None, Some("A".into())));
        assert_eq!(adjacent(&groups, "B"), (Some("A".into()), Some("".into())));
        assert_eq!(adjacent(&groups, ""), (Some("B".into()), None));
        assert_eq!(notes[0].group_meta.order, notes[2].group_meta.order);
        notes.remove(0);
        let mut restarted: Vec<Note> =
            serde_json::from_slice(&serde_json::to_vec(&notes).unwrap()).unwrap();
        assert!(!startup(&mut restarted));
        assert_eq!(order(&notes), order(&restarted));
    }

    #[test]
    fn imported_group_members_agree_after_startup() {
        let mut notes = vec![sample(); 3];
        for n in &mut notes {
            n.group = "A".into();
        }
        notes[1].in_workspace = true;
        notes[1].group_meta = GroupMeta {
            badge: Badge {
                favorite: true,
                color: 253,
                icon: 3,
            },
            order: Some(9),
        };
        notes[2].group_meta.badge.color = 6;
        assert!(startup(&mut notes));
        assert_eq!(notes[0].group_meta.badge.color, 0);
        assert_eq!(notes[0].group_meta.badge.icon, 3);
        assert!(notes
            .iter()
            .all(|n| n.in_workspace && n.group_meta == notes[0].group_meta));
    }
}
