//! Keep the local note separate while a linked file uses its editor.
use super::*;
use std::{
    io::{Read, Write},
    path::Path,
    rc::Rc,
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    MoveFileExW, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

pub const TIMER: usize = 76;
const LIMIT: usize = 32;
const MAX_BYTES: u64 = 512 * 1024;
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Tabs {
    paths: Vec<PathBuf>,
    selected: Option<usize>,
    #[serde(default)]
    positions: Vec<usize>,
    #[serde(default)]
    pub locked: bool,
}
fn markdown(p: &Path) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("markdown"))
}
fn local(p: &Path) -> bool {
    let Some(s) = p.to_str() else { return false };
    p.is_absolute()
        && s.as_bytes().get(1) == Some(&b':')
        && !s[2..].contains([':', '\0'])
        && !s.chars().any(char::is_control)
}
impl Tabs {
    pub fn empty(&self) -> bool {
        self.paths.is_empty()
    }
    pub fn sanitize(&mut self) {
        if self.paths.len() > LIMIT || self.paths.iter().any(|p| !local(p) || !markdown(p)) {
            *self = Self::default();
        }
        self.selected = self.selected.filter(|&i| i < self.paths.len());
        self.positions.resize(self.paths.len(), 0);
    }
    fn index(&self, path: &Path) -> Option<usize> {
        self.paths
            .iter()
            .position(|old| old == path || old.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
    }
    fn merge(&mut self, files: Vec<PathBuf>) -> bool {
        let mut first = None;
        for p in files {
            if !local(&p) || !markdown(&p) {
                continue;
            }
            let i = if let Some(i) = self.index(&p) {
                i
            } else {
                if self.paths.len() >= LIMIT {
                    continue;
                }
                self.paths.push(p);
                self.positions.push(0);
                self.paths.len() - 1
            };
            first.get_or_insert(i);
        }
        if first.is_some() {
            self.selected = first;
        }
        first.is_some()
    }
    fn close(&mut self) {
        if let Some(i) = self.selected {
            self.paths.remove(i);
            self.positions.remove(i);
            self.selected = self.paths.len().checked_sub(1).map(|last| last.min(i));
        }
    }
    pub fn remember(&mut self, scroll: usize) {
        if let Some(row) = self.selected.and_then(|i| self.positions.get_mut(i)) {
            *row = scroll;
        }
    }
    fn path(&self) -> Option<&Path> {
        self.paths.get(self.selected?).map(PathBuf::as_path)
    }
    pub fn names(&self) -> String {
        self.paths
            .iter()
            .map(|p| name(p))
            .collect::<Vec<_>>()
            .join(" ")
    }
}
fn name(p: &Path) -> &str {
    p.file_name().and_then(|n| n.to_str()).unwrap_or("Markdown")
}
struct Watch(HANDLE);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}
impl Watch {
    unsafe fn new(p: &Path) -> Option<Self> {
        let parent = p.parent()?.to_str()?;
        let h = FindFirstChangeNotificationW(
            wide(parent).as_ptr(),
            0,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
}
#[derive(Default)]
pub struct Reader {
    watch: Option<Watch>,
    text: Rc<str>,
    error: bool,
    ticks: u8,
    original_scroll: usize,
    mark: Option<Mark>,
    pub(super) original: Option<String>,
}
#[derive(Clone, Copy)]
struct Mark {
    fingerprint: u64,
    modified: Option<SystemTime>,
    bom: bool,
    crlf: bool,
    readonly: bool,
}
fn fingerprint(data: &[u8]) -> u64 {
    data.iter().fold(1469598103934665603, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(1099511628211)
    })
}
fn read_snapshot(path: &Path) -> Result<(String, Mark), &'static str> {
    let info =
        fs::metadata(path).map_err(|_| "文件已移走或无法访问。右键 → 关联文件 → 重新关联。")?;
    if !info.is_file() {
        return Err("路径不是文件。");
    }
    if info.len() > MAX_BYTES {
        return Err("文件超过 512 KiB，请在外部编辑器中打开。");
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "文件暂时无法读取，稍后会自动重试。")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("文件超过 512 KiB，请在外部编辑器中打开。");
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| "暂不支持此编码，请使用 UTF-8。")?;
    if raw.contains('\0') {
        return Err("文件中含二进制内容，无法预览。");
    }
    let text = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    Ok((
        text,
        Mark {
            fingerprint: fingerprint(&bytes),
            modified: info.modified().ok(),
            bom: bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            crlf: raw.contains("\r\n"),
            readonly: info.permissions().readonly(),
        },
    ))
}
#[cfg(test)]
fn read(path: &Path) -> Result<String, &'static str> {
    Ok(read_snapshot(path)?.0)
}
pub fn restore_scroll(h: HWND) {
    with(h, |v| {
        if let Some(i) = v.n.files.selected {
            v.scroll = v.n.files.positions[i].min(MAX_BYTES as usize)
        }
    });
}
pub fn active(h: HWND) -> bool {
    with(h, |v| v.n.files.path().is_some())
}
pub fn linked(h: HWND) -> bool {
    with(h, |v| !v.n.files.empty())
}
pub fn title(h: HWND) -> String {
    with(h, |v| {
        v.n.files.path().map_or(String::new(), |p| {
            let state = if v.reader.error {
                "未读取"
            } else {
                "只读"
            };
            let parent = p
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .unwrap_or("");
            let title = if v.n.title.is_empty() {
                parent
            } else {
                &v.n.title
            };
            if title.is_empty() {
                format!("{state} · {}", name(p))
            } else {
                format!("{state} · {}  /  {title}", name(p))
            }
        })
    })
}
pub fn text(h: HWND) -> Rc<str> {
    with(h, |v| v.reader.text.clone())
}
pub unsafe fn suspend(h: HWND) {
    KillTimer(h, TIMER);
    with(h, |v| {
        v.reader.watch = None;
        if v.reader.original.is_none() {
            v.reader.text = Rc::default();
        }
    });
}
pub unsafe fn start(h: HWND) {
    if editing(h) {
        return;
    }
    suspend(h);
    let Some(path) = with(h, |v| {
        let t = &v.n.files;
        if v.hidden || v.n.fold {
            return None;
        }
        t.path().map(Path::to_owned)
    }) else {
        return;
    };
    let watch = Watch::new(&path);
    with(h, |v| {
        v.reader.watch = watch;
        v.reader.ticks = 0;
    });
    reload(h, &path);
    SetTimer(h, TIMER, 750, None);
}
fn reload(h: HWND, p: &Path) -> bool {
    let result = read_snapshot(p);
    let error = result.is_err();
    let (text, mark) = match result {
        Ok((t, m)) => (t, Some(m)),
        Err(e) => (e.into(), None),
    };
    with(h, |v| {
        let r = &mut v.reader;
        r.mark = mark;
        if error == r.error && text == r.text.as_ref() {
            return false;
        }
        r.error = error;
        r.text = Rc::from(text);
        true
    })
}
pub fn editing(h: HWND) -> bool {
    with(h, |v| v.reader.original.is_some())
}
pub unsafe fn begin_edit(h: HWND) -> bool {
    if !active(h) || editing(h) || with(h, |v| v.editing || v.n.fold || v.reader.mark.is_none()) {
        return false;
    }
    if with(h, |v| {
        v.n.files.locked || v.reader.mark.is_some_and(|m| m.readonly)
    }) {
        warn("此文件关联已锁定或文件本身是只读的。");
        return false;
    }
    let text = text(h);
    let e = with(h, |v| v.edit);
    let original = contents(e);
    with(h, |v| v.reader.original = Some(original));
    if SetWindowTextW(e, wide(&text).as_ptr()) == 0 {
        with(h, |v| v.reader.original = None);
        return false;
    }
    SendMessageW(e, 0xcd, 0, 0);
    super::edit(h, true);
    true
}
pub unsafe fn toggle_lock(h: HWND) {
    with(h, |v| v.n.files.locked = !v.n.files.locked);
    dirty();
}
pub unsafe fn save_as(h: HWND) {
    if !active(h) || with(h, |v| v.reader.mark.is_none()) {
        return;
    }
    let body = if editing(h) {
        contents(with(h, |v| v.edit))
    } else {
        text(h).to_string()
    };
    let Some(path) = super::pick_file(
        h,
        true,
        w!("Markdown 文件\0*.md;*.markdown\0\0"),
        true,
        w!("md"),
    ) else {
        return;
    };
    if !handles().contains(&h) {
        return;
    }
    if with(h, |v| {
        v.n.files.path().is_some_and(|p| {
            p.to_string_lossy()
                .eq_ignore_ascii_case(&path.to_string_lossy())
        })
    }) {
        warn("另存为请选择其他文件。");
        return;
    }
    if let Err(e) = write_target(&path, body.as_bytes(), true) {
        warn(e)
    } else {
        dirty();
    }
}
unsafe fn write_atomic(path: &Path, data: &[u8]) -> Result<(), &'static str> {
    write_target(path, data, false)
}
unsafe fn write_target(path: &Path, data: &[u8], allow_new: bool) -> Result<(), &'static str> {
    if data.len() as u64 > MAX_BYTES {
        return Err("文件超过 512 KiB，未写入。");
    }
    let permissions = match fs::metadata(path) {
        Ok(info) if info.is_file() && !info.permissions().readonly() => Some(info.permissions()),
        Err(e) if allow_new && e.kind() == std::io::ErrorKind::NotFound => None,
        _ => return Err("文件已只读或不可访问。"),
    };
    let tmp = path.with_extension(format!("md.{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|_| "无法创建临时文件，请检查目录权限。")?;
    let result = f.write_all(data).and_then(|_| f.sync_all()).and_then(|_| {
        if let Some(mode) = permissions.as_ref() {
            f.set_permissions(mode.clone())
        } else {
            Ok(())
        }
    });
    drop(f);
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("写入失败，编辑内容仍保留在便签中。");
    }
    let Some(tmp_name) = tmp.to_str() else {
        return Err("文件路径无法转换。");
    };
    let Some(path_name) = path.to_str() else {
        return Err("文件路径无法转换。");
    };
    if MoveFileExW(
        wide(tmp_name).as_ptr(),
        wide(path_name).as_ptr(),
        MOVEFILE_WRITE_THROUGH
            | if permissions.is_some() {
                MOVEFILE_REPLACE_EXISTING
            } else {
                0
            },
    ) == 0
    {
        let _ = fs::remove_file(tmp);
        return Err("无法替换原文件，编辑内容仍保留在便签中。");
    }
    Ok(())
}
pub unsafe fn finish_edit(h: HWND) -> bool {
    if !editing(h) {
        return true;
    }
    let local = contents(with(h, |v| v.edit))
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let Some(path) = with(h, |v| v.n.files.path().map(Path::to_owned)) else {
        return false;
    };
    let Some(mark) = with(h, |v| v.reader.mark) else {
        return false;
    };
    let Ok((external, now)) = read_snapshot(&path) else {
        warn("原文件无法读取，编辑内容仍保留在轻笺中。");
        return false;
    };
    if local == text(h).as_ref() {
        restore_local(h);
        start(h);
        return true;
    }
    let mut out = local.clone();
    if now.fingerprint != mark.fingerprint || now.modified != mark.modified {
        let Some(choice) = prompt(h, "文件已被外部修改", "合并 / 覆盖 / 取消") else {
            return false;
        };
        match choice.trim() {
            "覆盖" => {}
            "合并" => out = format!("{external}\n\n<!-- 轻笺本地编辑 -->\n{local}"),
            _ => {
                warn("已取消保存，编辑内容仍保留在轻笺中。");
                return false;
            }
        }
    }
    let mut data = Vec::new();
    if now.bom {
        data.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    let bytes = if now.crlf {
        out.replace("\n", "\r\n").into_bytes()
    } else {
        out.as_bytes().to_vec()
    };
    data.extend_from_slice(&bytes);
    if let Err(e) = write_atomic(&path, &data) {
        warn(e);
        return false;
    }
    restore_local(h);
    start(h);
    true
}
unsafe fn restore_local(h: HWND) {
    let (e, original) = with(h, |v| (v.edit, v.reader.original.clone().unwrap()));
    SetWindowTextW(e, wide(&original).as_ptr());
    SendMessageW(e, 0xcd, 0, 0);
    with(h, |v| v.reader.original = None);
}
pub unsafe fn tick(h: HWND) {
    let Some(path) = with(h, |v| {
        if v.hidden || v.n.fold || v.n.files.selected.is_none() || v.reader.original.is_some() {
            return None;
        }
        let r = &mut v.reader;
        r.ticks += 1;
        let fallback = r.ticks >= 8;
        if fallback {
            r.ticks = 0;
        }
        if let Some(w) = &r.watch {
            match WaitForSingleObject(w.0, 0) {
                WAIT_TIMEOUT if !fallback || !r.error => return None,
                WAIT_TIMEOUT => {}
                WAIT_OBJECT_0 if FindNextChangeNotification(w.0) != 0 => {}
                _ => r.watch = None,
            }
        } else if !fallback {
            return None;
        }
        let p = v.n.files.path()?;
        if r.watch.is_none() {
            r.watch = Watch::new(p);
        }
        Some(p.to_owned())
    }) else {
        return;
    };
    if reload(h, &path) {
        render(h);
    }
}
unsafe fn update(h: HWND, change: impl FnOnce(&mut Tabs)) {
    edit(h, false);
    if editing(h) {
        return;
    }
    with(h, |v| {
        let t = &mut v.n.files;
        if t.selected.is_none() {
            v.reader.original_scroll = v.scroll;
        }
        t.remember(v.scroll);
        change(t);
        v.scroll = t
            .selected
            .map_or(v.reader.original_scroll, |i| t.positions[i]);
        v.soft_start = 0;
    });
    start(h);
    render(h);
    dirty();
}
pub unsafe fn select(h: HWND, i: Option<usize>) {
    update(h, |t| t.selected = i.filter(|&i| i < t.paths.len()));
}
pub unsafe fn cycle(h: HWND, back: bool) {
    let i = with(h, |v| {
        let t = &v.n.files;
        if t.empty() {
            return None;
        }
        let n = t.paths.len();
        Some(
            t.selected
                .map_or(0, |i| if back { (i + n - 1) % n } else { (i + 1) % n }),
        )
    });
    if i.is_some() {
        select(h, i);
    }
}
fn project(dir: &Path) -> Vec<PathBuf> {
    [
        "TODO",
        "DONE",
        "README",
        "PLAN",
        "HANDOFF",
        "AGENTS",
        "CHANGELOG",
    ]
    .into_iter()
    .map(|name| dir.join(format!("{name}.md")))
    .filter(|p| p.is_file())
    .collect()
}
pub unsafe fn attach(h: HWND, paths: Vec<PathBuf>) {
    if !handles().contains(&h) {
        return;
    }
    let mut files = vec![];
    for p in paths {
        if !local(&p) {
            continue;
        }
        if p.is_dir() {
            files.extend(project(&p))
        } else if markdown(&p) && p.is_file() {
            files.push(p)
        }
    }
    let mut ok = false;
    update(h, |t| ok = t.merge(files));
    if !ok {
        warn("请选择本地 .md、.markdown 或含常用文档的项目文件夹。每张便签最多 32 个文件。");
    }
}
pub unsafe fn drop_files(h: HWND, drop: HDROP) {
    let count = DragQueryFileW(drop, u32::MAX, nil(), 0);
    let mut files = vec![];
    for i in 0..count.min(LIMIT as u32) {
        let mut buf = vec![0u16; DragQueryFileW(drop, i, nil(), 0) as usize + 1];
        let len = DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
        if let Ok(s) = String::from_utf16(&buf[..len as usize]) {
            files.push(s.into())
        }
    }
    DragFinish(drop);
    attach(h, files);
}
fn decode_selection(buf: &[u16]) -> Vec<PathBuf> {
    let mut names = buf
        .split(|&c| c == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16);
    let Some(Ok(base)) = names.next() else {
        return vec![];
    };
    let base = PathBuf::from(base);
    let files: Vec<_> = names.flatten().map(|n| base.join(n)).collect();
    if files.is_empty() {
        vec![base]
    } else {
        files
    }
}
unsafe fn pick(h: HWND, multi: bool) -> Vec<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut d: OPENFILENAMEW = zeroed();
    let mut buf = vec![0u16; 65536];
    d.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    d.hwndOwner = h;
    d.lpstrFile = buf.as_mut_ptr();
    d.nMaxFile = buf.len() as u32;
    d.lpstrFilter = w!("Markdown 文档\0*.md;*.markdown\0\0");
    d.Flags = OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR
        | if multi { OFN_ALLOWMULTISELECT } else { 0 };
    if GetOpenFileNameW(&mut d) == 0 {
        return vec![];
    }
    decode_selection(&buf)
}
pub unsafe fn command(h: HWND, id: i32) {
    let current = with(h, |v| v.n.files.path().map(Path::to_owned));
    match id {
        870 => {
            let files = pick(h, true);
            if !files.is_empty() {
                attach(h, files);
            }
        }
        871 => select(h, None),
        872 => {
            start(h);
            render(h);
        }
        873 => update(h, Tabs::close),
        874 => {
            if let Some(p) = pick(h, false).pop().filter(|p| local(p) && markdown(p)) {
                if handles().contains(&h) {
                    update(h, |t| {
                        if let Some(i) = t.index(&p) {
                            t.selected = Some(i)
                        } else if let Some(i) = t.selected {
                            t.paths[i] = p;
                            t.positions[i] = 0;
                        }
                    });
                }
            }
        }
        875 | 876 => {
            let Some(p) = current else { return };
            if !p.is_file() {
                warn("文件无法访问，请重新关联。");
                return;
            }
            let app = if id == 875 {
                "notepad.exe"
            } else {
                "explorer.exe"
            };
            let Some(root) = std::env::var_os("SystemRoot") else {
                return;
            };
            let mut cmd = std::process::Command::new(PathBuf::from(root).join(app));
            if id == 876 {
                cmd.arg("/select,");
            }
            if cmd.arg(p).spawn().is_err() {
                warn("无法打开文件或所在位置。");
            }
        }
        877 => {
            let names = with(h, |v| {
                v.n.files
                    .paths
                    .iter()
                    .map(|p| p.display().to_string().replace('&', "&&"))
                    .collect::<Vec<_>>()
            });
            if let Some(i) =
                archive_ui::choose(h, "选择文档", names.len(), |i| names[i].clone())
            {
                if handles().contains(&h) {
                    select(h, Some(i))
                }
            }
        }
        878 | 879 => update(h, |t| {
            if let Some(i) = t.selected {
                let j = if id == 878 {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(t.paths.len() - 1)
                };
                t.paths.swap(i, j);
                t.positions.swap(i, j);
                t.selected = Some(j);
            }
        }),
        _ => {}
    }
}

fn strip(width: i32, n: usize, i: usize) -> (usize, i32, i32) {
    let usable = (width - px(46)).max(1);
    let count = (usable / px(65)).clamp(1, 6).min(n as i32).max(1);
    let start = i
        .saturating_sub((count / 2) as usize)
        .min(n.saturating_sub(count as usize));
    (start, count, usable / count)
}
pub(super) unsafe fn draw(
    h: HWND,
    dc: HDC,
    s: &Style,
    w: i32,
    bar: i32,
    regions: &mut Vec<Region>,
) {
    let f = typeface(s, 13, false, false);
    let bold = typeface(s, 13, true, false);
    let old = SelectObject(dc, f);
    with(h, |v| {
        let t = &v.n.files;
        let Some(index) = t.selected else { return };
        let (first, count, step) = strip(w, t.paths.len(), index);
        let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_CENTER;
        for j in 0..count {
            let i = first + j as usize;
            let x = px(9) + j * step;
            let path = &t.paths[i];
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("MD");
            let duplicate = t
                .paths
                .iter()
                .any(|other| other != path && other.file_stem() == path.file_stem());
            let tab = if duplicate {
                let dir = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                format!("{dir} / {stem}")
            } else {
                stem.into()
            };
            SelectObject(dc, if i == index { bold } else { f });
            label(dc, &tab, x + px(3), bar, x + step - px(3), px(29), flags);
            if i == index {
                let mut pill = Region::new(
                    x + px(3),
                    bar + px(2),
                    step - px(6),
                    px(25),
                    s.ink,
                    note_accent(s),
                );
                pill.radius = px(7);
                regions.push(pill);
            }
        }
        SelectObject(dc, f);
        label(dc, "＋", w - px(37), bar, w - px(6), px(29), flags);
    });
    SelectObject(dc, old);
    DeleteObject(f);
    DeleteObject(bold);
}
pub unsafe fn click(h: HWND, x: i32, y: i32) {
    if y > header(h) + px(31) || with(h, |v| v.n.fold) {
        return;
    }
    let w = rect(h).right;
    if x >= w - px(37) {
        command(h, 870);
        return;
    }
    let i = with(h, |v| {
        let t = &v.n.files;
        let (first, count, step) = strip(w, t.paths.len(), t.selected?);
        let j = (x - px(9)) / step.max(1);
        (x >= px(9) && j < count).then_some(first + j as usize)
    });
    if i.is_some() && with(h, |v| v.n.files.selected != i) {
        select(h, i);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_and_tab_order() {
        let paths = decode_selection(&wide("C:\\项目\0TODO.md\0DONE.md\0README.MD\0"));
        assert_eq!(paths.len(), 3);
        let mut t = Tabs::default();
        assert!(t.merge(paths.clone()));
        assert!(t.merge(vec![PathBuf::from(r"C:\项目\todo.md")]));
        t.remember(7);
        assert!(t.merge(vec![paths[1].clone()]));
        assert_eq!(t.paths.len(), 3);
        t.close();
        assert_eq!(t.path(), Some(paths[2].as_path()));
        assert_eq!(t.positions, vec![7, 0]);
        let mut back: Tabs = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        back.sanitize();
        assert_eq!(back.path(), t.path());
        assert!(!back.merge(vec![
            PathBuf::from("relative.md"),
            PathBuf::from(r"C:\docs\bad.txt"),
            PathBuf::from(r"\\host\docs\test.md")
        ]));
        assert_eq!(
            decode_selection(&wide(r"C:\项目\TODO.md")),
            vec![paths[0].clone()]
        );
    }
    #[test]
    fn read_only_project_files() {
        let root =
            std::env::temp_dir().join(format!("leaf-md-{}-{}", std::process::id(), unsafe {
                GetCurrentThreadId()
            }));
        fs::create_dir(&root).unwrap();
        let p = root.join("todo.md");
        let raw = "\u{feff}# 项目\r\n- [ ] 写作\r\n";
        fs::write(&p, raw).unwrap();
        assert_eq!(project(&root).len(), 1);
        assert_eq!(read(&p).unwrap(), "# 项目\n- [ ] 写作\n");
        assert_eq!(fs::read(&p).unwrap(), raw.as_bytes());
        for bytes in [vec![255], vec![0], vec![32; MAX_BYTES as usize + 1]] {
            fs::write(&p, bytes).unwrap();
            assert!(read(&p).is_err());
        }
        fs::remove_file(&p).unwrap();
        assert!(read(&p).is_err());
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn save_as_creates_a_new_file_but_regular_save_requires_an_original() {
        let root = std::env::temp_dir().join(format!("leaf-save-as-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("copy.md");
        unsafe {
            assert!(write_atomic(&path, b"lost").is_err());
            write_target(&path, b"", true).unwrap();
            assert_eq!(read_snapshot(&path).unwrap().0, "");
            write_atomic(&path, b"test").unwrap();
        }
        assert_eq!(fs::read(&path).unwrap(), b"test");
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn atomic_write_preserves_bom_and_crlf() {
        let root = std::env::temp_dir().join(format!("leaf-md-write-{}", std::process::id()));
        let _ = fs::create_dir(&root);
        let path = root.join("write.md");
        fs::write(&path, b"\xEF\xBB\xBFone\r\ntwo").unwrap();
        let (_, mark) = read_snapshot(&path).unwrap();
        let body = "three\nfour";
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(body.replace("\n", "\r\n").as_bytes());
        unsafe {
            write_atomic(&path, &bytes).unwrap();
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(mark.bom && mark.crlf);
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }
}
