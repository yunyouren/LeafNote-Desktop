//! Keep the local note separate while a linked file uses its editor.
mod decision;
use super::*;
use std::{
    io::{Read, Write},
    path::Path,
    rc::Rc,
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    MoveFileExW, ReplaceFileW, FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, MOVEFILE_WRITE_THROUGH,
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
            FILE_NOTIFY_CHANGE_ATTRIBUTES
                | FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_SIZE,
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
    state: EditState,
    busy: bool,
    watch: Option<Watch>,
    text: Rc<str>,
    error: bool,
    ticks: u8,
    original_scroll: usize,
    mark: Option<Mark>,
    pub(super) original: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Mark {
    fingerprint: u64,
    modified: Option<SystemTime>,
    bom: bool,
    crlf: bool,
    cr: bool,
    readonly: bool,
}
fn fingerprint(data: &[u8]) -> u64 {
    data.iter().fold(1469598103934665603, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(1099511628211)
    })
}
fn read_snapshot(path: &Path) -> Result<(String, Mark), &'static str> {
    let file =
        fs::File::open(path).map_err(|_| "文件已移走或无法访问。右键 → 关联文件 → 重新关联。")?;
    let info = file.metadata().map_err(|_| "文件信息无法读取。")?;
    if !info.is_file() {
        return Err("路径不是文件。");
    }
    if info.len() > MAX_BYTES {
        return Err("文件超过 512 KiB，请在外部编辑器中打开。");
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "文件暂时无法读取，稍后会自动重试。")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("文件超过 512 KiB，请在外部编辑器中打开。");
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| "暂不支持此编码，请使用 UTF-8。")?;
    if raw.contains('\0') {
        return Err("文件中含二进制内容，无法预览。");
    }
    let text = normalized(raw.strip_prefix('\u{feff}').unwrap_or(raw));
    Ok((
        text,
        Mark {
            fingerprint: fingerprint(&bytes),
            modified: info.modified().ok(),
            bom: bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            crlf: raw.contains("\r\n"),
            cr: raw.contains('\r') && !raw.contains('\n'),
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
    let inline = editing(h) && editor::toolbar(h) == 0;
    with(h, |v| {
        v.n.files.path().map_or(String::new(), |p| {
            let state = if v.reader.error {
                "未读取 · "
            } else if inline {
                match v.reader.state {
                    EditState::Changed => "未保存 · ",
                    EditState::Conflict => "有冲突 · ",
                    EditState::Failed => "保存失败 · ",
                    EditState::Copied => "已存副本 · ",
                    EditState::Clean => "编辑中 · ",
                }
            } else if v.n.files.locked {
                "已锁定 · "
            } else if v.reader.mark.is_some_and(|m| m.readonly) {
                "只读 · "
            } else {
                ""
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
                format!("{state}{}", name(p))
            } else {
                format!("{state}{}  /  {title}", name(p))
            }
        })
    })
}
// A linked document temporarily occupies the editor. Manager search should
// still index the local note and its file names, never an external draft.
pub(crate) unsafe fn local_body(h: HWND) -> String {
    with(h, |v| v.reader.original.clone()).unwrap_or_else(|| contents(with(h, |v| v.edit)))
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
        let permission_changed = r.mark.map(|m| m.readonly) != mark.map(|m| m.readonly);
        r.mark = mark;
        if !permission_changed && error == r.error && text == r.text.as_ref() {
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
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum EditState {
    #[default]
    Clean,
    Changed,
    Conflict,
    Failed,
    Copied,
}

pub fn status(h: HWND) -> (&'static str, bool) {
    with(h, |v| match v.reader.state {
        EditState::Clean => ("编辑中", false),
        EditState::Changed => ("未保存", false),
        EditState::Conflict => ("有冲突", true),
        EditState::Failed => ("保存失败", true),
        EditState::Copied => ("已存副本", false),
    })
}
pub fn locked(h: HWND) -> bool {
    with(h, |v| {
        v.n.files.locked || v.reader.mark.is_some_and(|m| m.readonly)
    })
}
pub fn readable(h: HWND) -> bool {
    with(h, |v| {
        v.reader.mark.is_some() && !v.reader.error && !v.n.fold
    })
}
pub fn busy(h: HWND) -> bool {
    with(h, |v| v.reader.busy)
}
pub unsafe fn changed(h: HWND) {
    if with(h, |v| {
        let r = &mut v.reader;
        v.editing
            && !r.busy
            && std::mem::replace(&mut r.state, EditState::Changed) != EditState::Changed
    }) {
        InvalidateRect(h, null(), 0);
    }
}

// Native dialogs pump messages. A second save, close, or tab switch must never
// re-enter the same session while a decision about its contents is pending.
unsafe fn exclusive(h: HWND, op: impl FnOnce() -> bool) -> bool {
    if with(h, |v| std::mem::replace(&mut v.reader.busy, true)) {
        return false;
    }
    let ok = op();
    if !handles().contains(&h) {
        return false;
    }
    with(h, |v| v.reader.busy = false);
    InvalidateRect(h, null(), 0);
    ok
}

fn normalized(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}
fn encode(body: &str, m: Mark) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 3);
    if m.bom {
        out.extend_from_slice(b"\xef\xbb\xbf");
    }
    if m.crlf {
        out.extend_from_slice(body.replace('\n', "\r\n").as_bytes());
    } else if m.cr {
        out.extend_from_slice(body.replace('\n', "\r").as_bytes());
    } else {
        out.extend_from_slice(body.as_bytes());
    }
    out
}

pub unsafe fn begin_edit(h: HWND) -> bool {
    if !active(h) || editing(h) || !readable(h) || with(h, |v| v.editing) || busy(h) {
        return false;
    }
    if locked(h) {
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
    editor::sync_editor(h);
    SendMessageW(e, 0xcd, 0, 0);
    super::edit(h, true);
    with(h, |v| v.reader.state = EditState::Clean);
    InvalidateRect(h, null(), 0);
    true
}
pub unsafe fn toggle_lock(h: HWND) {
    if !active(h) || editing(h) || busy(h) {
        return;
    }
    with(h, |v| v.n.files.locked = !v.n.files.locked);
    render(h);
    dirty();
}
pub unsafe fn save_as(h: HWND) {
    if !active(h) || !readable(h) {
        return;
    }
    exclusive(h, || {
        let Some(path) = super::pick_file(
            h,
            true,
            w!("Markdown 文件\0*.md;*.markdown\0\0"),
            true,
            w!("md"),
        ) else {
            return false;
        };
        if !handles().contains(&h) {
            return false;
        }
        match save_copy(h, &path) {
            Ok(()) => true,
            Err(e) => {
                warn(e);
                false
            }
        }
    });
}

fn same_file(a: &Path, b: &Path) -> bool {
    if a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) {
        return true;
    }
    matches!((fs::canonicalize(a),fs::canonicalize(b)),(Ok(a),Ok(b)) if a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
}
pub(crate) unsafe fn save_copy(h: HWND, path: &Path) -> Result<(), &'static str> {
    if !local(path) || !markdown(path) {
        return Err("请在本地选择 .md 或 .markdown 文件。");
    }
    let (source, mark) = with(h, |v| (v.n.files.path().map(Path::to_owned), v.reader.mark));
    let (Some(source), Some(mark)) = (source, mark) else {
        return Err("没有可读取的文件。");
    };
    if same_file(&source, path) {
        return Err("另存为请选择其他文件。");
    }
    let body = if editing(h) {
        normalized(&contents(with(h, |v| v.edit)))
    } else {
        text(h).to_string()
    };
    write_target(path, &encode(&body, mark), true, None)?;
    if editing(h) {
        with(h, |v| v.reader.state = EditState::Copied);
    }
    Ok(())
}

unsafe fn write_target(
    path: &Path,
    data: &[u8],
    allow_new: bool,
    expected: Option<Mark>,
) -> Result<(), &'static str> {
    if data.len() as u64 > MAX_BYTES {
        return Err("文件超过 512 KiB，未写入。");
    }
    let exists = match fs::symlink_metadata(path) {
        Ok(info) if info.is_file() && !info.permissions().readonly() => true,
        Err(e) if allow_new && e.kind() == std::io::ErrorKind::NotFound => false,
        _ => return Err("文件已只读、是符号链接或不可访问。"),
    };
    let tmp = path.with_extension(format!("md.{}.tmp", std::process::id()));
    let path_name = wide(path.to_str().ok_or("文件路径无法转换。")?);
    let tmp_name = wide(tmp.to_str().ok_or("临时路径无法转换。")?);
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|_| "无法创建临时文件，请检查目录权限。")?;
    let result = (|| {
        let flushed = f.write_all(data).and_then(|_| f.sync_all());
        drop(f);
        flushed.map_err(|_| "写入失败，编辑内容仍保留在便签中。")?;
        if let Some(mark) = expected {
            // Includes time spent in a conflict dialog and flushing the temporary file.
            let (_, latest) = read_snapshot(path)?;
            if latest != mark || latest.readonly {
                return Err("文件又有变化。本次未写入，请重新保存。");
            }
        }
        let ok = if exists {
            // Preserve the destination's access control list and file attributes.
            ReplaceFileW(
                path_name.as_ptr(),
                tmp_name.as_ptr(),
                null(),
                0,
                null(),
                null(),
            )
        } else {
            // No replace flag. A file created after the picker returned wins.
            MoveFileExW(
                tmp_name.as_ptr(),
                path_name.as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err("无法替换目标文件。请检查占用和权限，或另存为副本。");
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
unsafe fn save_changes(h: HWND, discard: bool) -> Result<bool, &'static str> {
    let local = normalized(&contents(with(h, |v| v.edit)));
    if local == text(h).as_ref() {
        return Ok(true);
    }
    let path = with(h, |v| v.n.files.path().map(Path::to_owned)).ok_or("文件关联不可用。")?;
    if discard {
        return Ok(decision::ask(h, &path, false) == decision::DISCARD);
    }
    if locked(h) {
        return Err("此文件已锁定，请另存为副本。");
    }
    let mark = with(h, |v| v.reader.mark).ok_or("没有可比较的文件记录。")?;
    let (external, now) =
        read_snapshot(&path).map_err(|_| "原文件无法读取，编辑内容仍保留在轻笺中。")?;
    if now.readonly {
        return Err("原文件已变为只读，请另存为副本。");
    }
    if external == local {
        return Ok(true);
    }
    let out = if now != mark {
        with(h, |v| v.reader.state = EditState::Conflict);
        InvalidateRect(h, null(), 0);
        match decision::ask(h, &path, true) {
            decision::MERGE => format!("{external}\n\n<!-- 轻笺本地编辑 -->\n{local}"),
            decision::REPLACE => local,
            _ => return Ok(false),
        }
    } else {
        local
    };
    if !handles().contains(&h) {
        return Ok(false);
    }
    let bytes = encode(&out, now);
    write_target(&path, &bytes, false, Some(now))?;
    // If another program updates the file immediately, retain our draft.
    if !read_snapshot(&path).is_ok_and(|(_, m)| m.fingerprint == fingerprint(&bytes)) {
        return Err("写入后未能核对文件内容，编辑仍保留，请检查原文件。");
    }
    Ok(true)
}
unsafe fn end_session(h: HWND, discard: bool) -> bool {
    if !editing(h) {
        return true;
    }
    exclusive(h, || {
        let ready = match save_changes(h, discard) {
            Err(e) => {
                with(h, |v| v.reader.state = EditState::Failed);
                warn(e);
                false
            }
            Ok(done) => done,
        };
        if !ready || !handles().contains(&h) {
            return false;
        }
        let (e, original) = with(h, |v| (v.edit, v.reader.original.clone().unwrap()));
        if SetWindowTextW(e, wide(&original).as_ptr()) == 0 {
            warn("无法恢复便签正文，已保留编辑窗口。");
            return false;
        }
        with(h, |v| {
            v.reader.original = None;
            v.reader.state = EditState::Clean;
        });
        editor::sync_editor(h);
        SendMessageW(e, 0xcd, 0, 0);
        start(h);
        true
    })
}
pub unsafe fn finish_edit(h: HWND) -> bool {
    end_session(h, false)
}
pub unsafe fn discard(h: HWND) {
    if editing(h) && end_session(h, true) {
        super::edit(h, false);
    }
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
    if busy(h) {
        return;
    }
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
    // Only check known project entries. Never walk a repository recursively.
    [
        "TODO",
        "DONE",
        "README",
        "PLAN",
        "STATE",
        "HANDOFF",
        "AGENTS",
        "CHANGELOG",
    ]
    .into_iter()
    .map(|name| dir.join(format!("{name}.md")))
    .chain(
        ["TODO", "DONE", "PLAN", "STATE", "HANDOFF"]
            .into_iter()
            .map(|name| dir.join("docs/ai").join(format!("{name}.md"))),
    )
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
    if !ok && !editing(h) && !busy(h) {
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

pub const STRIP: i32 = 31;
struct Strip {
    first: usize,
    count: i32,
    step: i32,
    action: i32,
    plus: i32,
}
impl Strip {
    fn new(width: i32, n: usize, index: usize) -> Self {
        let plus = width - px(38);
        let action = plus - px(58);
        let usable = (action - px(10)).max(1);
        let count = (usable / px(68).max(1)).clamp(1, 6).min(n as i32).max(1);
        let first = index
            .saturating_sub((count / 2) as usize)
            .min(n.saturating_sub(count as usize));
        Self {
            first,
            count,
            step: (usable / count).max(1),
            action,
            plus,
        }
    }
    fn tab(&self, x: i32) -> Option<usize> {
        let offset = x - px(10);
        (offset >= 0 && offset < self.count * self.step)
            .then(|| self.first + (offset / self.step) as usize)
    }
    fn left(&self, index: usize) -> i32 {
        px(10) + (index - self.first) as i32 * self.step
    }
}
fn layout_for(h: HWND, w: i32) -> (Strip, usize) {
    with(h, |v| {
        let t = &v.n.files;
        let index = t.selected.unwrap_or(0);
        (Strip::new(w, t.paths.len(), index), index)
    })
}
fn tab_name(t: &Tabs, i: usize) -> String {
    let path = &t.paths[i];
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("MD");
    if t.paths.iter().enumerate().any(|(j, other)| {
        j != i
            && other
                .file_stem()
                .zip(path.file_stem())
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    }) {
        let dir = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .unwrap_or("");
        format!("{dir} / {stem}")
    } else {
        stem.into()
    }
}
pub(super) fn lines(h: HWND, w: i32, bar: i32, s: &Style, mut paint: impl FnMut(RECT, u32, u32)) {
    let (strip, i) = layout_for(h, w);
    let left = strip.left(i);
    let bottom = bar + px(STRIP);
    let accent = mix(s.ink, note_accent(s), 146);
    paint(
        RECT {
            left: px(12),
            right: w - px(12),
            top: bottom - 1,
            bottom,
        },
        s.ink,
        46,
    );
    paint(
        RECT {
            left: left + px(6),
            right: left + strip.step - px(6),
            top: bottom - px(2).max(2),
            bottom,
        },
        accent,
        255,
    );
    paint(
        RECT {
            left: strip.action,
            right: strip.action + 1,
            top: bar + px(7),
            bottom: bottom - px(7),
        },
        s.ink,
        55,
    );
}
pub(super) unsafe fn draw(
    h: HWND,
    dc: HDC,
    s: &Style,
    w: i32,
    bar: i32,
    mut regions: Option<&mut Vec<Region>>,
) {
    let (strip, index) = layout_for(h, w);
    let in_editor = regions.is_none();
    let (bg, fg) = if in_editor {
        let (bg, fg, _) = editor::colors(h);
        (bg, fg)
    } else {
        (s.bg, s.ink)
    };
    let f = typeface(s, 13, false, false);
    let mut strong = s.clone();
    strong.bold = true;
    let bold = typeface(&strong, 13, false, false);
    let old = SelectObject(dc, f);
    let muted = mix(fg, bg, 46);
    let mut item = |text: &str, x: i32, right: i32, color: u32, emphasis: bool| {
        SelectObject(dc, if emphasis { bold } else { f });
        if let Some(ref mut r) = regions {
            label(
                dc,
                text,
                x,
                bar,
                right,
                px(29),
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_CENTER,
            );
            r.push(Region::new(x, bar, right - x, px(29), color, AUTO));
        } else {
            editor::draw_text(dc, text, x, bar, right, px(29), color, DT_CENTER);
        }
    };
    for i in strip.first..strip.first + strip.count as usize {
        let x = strip.left(i);
        let name = with(h, |v| tab_name(&v.n.files, i));
        item(
            &name,
            x + px(3),
            x + strip.step - px(3),
            if index == i { fg } else { muted },
            index == i,
        );
    }
    let action = if in_editor {
        "另存为"
    } else if !readable(h) {
        "重试"
    } else if locked(h) {
        "只读"
    } else {
        "编辑"
    };
    item(
        action,
        strip.action + px(2),
        strip.plus,
        if locked(h) {
            muted
        } else {
            mix(fg, note_accent(s), 70)
        },
        true,
    );
    item("＋", strip.plus, w - px(6), fg, true);
    SelectObject(dc, old);
    DeleteObject(f);
    DeleteObject(bold);
    if in_editor {
        lines(h, w, bar, s, |r, c, a| editor::fill(dc, r, mix(bg, c, a)));
    }
}

pub unsafe fn click(h: HWND, x: i32, y: i32) {
    if y < header(h) || y >= header(h) + px(STRIP) || with(h, |v| v.n.fold) || busy(h) {
        return;
    }
    let w = rect(h).right;
    let (strip, index) = layout_for(h, w);
    if x >= strip.plus && x < w - px(6) {
        command(h, 870);
    } else if x >= strip.action && x < strip.plus {
        if editing(h) {
            save_as(h);
        } else if !readable(h) {
            command(h, 872);
        } else if locked(h) {
            menu(h);
        } else {
            begin_edit(h);
        }
    } else if let Some(i) = strip.tab(x) {
        if i != index {
            select(h, Some(i));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_bounds_match_clicks_for_every_selected_position() {
        for dpi in [96, 120, 144, 168, 192] {
            let _scope = display::enter(dpi);
            for width in [220, 281, 520, 1090] {
                for n in 1..=LIMIT {
                    for i in 0..n {
                        let a = Strip::new(px(width), n, i);
                        assert!(i >= a.first && i < a.first + a.count as usize);
                        assert_eq!(a.tab(a.left(i) + a.step / 2), Some(i));
                        assert_eq!(a.tab(px(10) - 1), None);
                        assert_eq!(a.tab(a.action), None);
                        assert_eq!(a.tab(a.plus), None);
                    }
                }
            }
        }
    }
    #[test]
    fn known_project_paths_do_not_recurse() {
        let dir = std::env::temp_dir().join(format!("leaf-docs-{}", std::process::id()));
        let sub = dir.join("docs/ai");
        fs::create_dir_all(&sub).unwrap();
        for name in [
            "STATE.md",
            "docs/ai/STATE.md",
            "docs/ai/TODO.md",
            "docs/ai/other.md",
        ] {
            fs::write(dir.join(name), "test").unwrap();
        }
        assert_eq!(
            project(&dir),
            [
                dir.join("STATE.md"),
                sub.join("TODO.md"),
                sub.join("STATE.md")
            ]
        );
        let mut t = Tabs::default();
        assert!(t.merge(project(&dir)));
        assert_eq!(tab_name(&t, 2), "ai / STATE");
        for name in [
            "STATE.md",
            "docs/ai/STATE.md",
            "docs/ai/TODO.md",
            "docs/ai/other.md",
        ] {
            fs::remove_file(dir.join(name)).unwrap();
        }
        fs::remove_dir(sub).unwrap();
        fs::remove_dir(dir.join("docs")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn guarded_replace_rechecks_changes_and_preserves_bytes_on_failure() {
        let dir = std::env::temp_dir().join(format!("leaf-recheck-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let p = dir.join("original.md");
        let temp = p.with_extension(format!("md.{}.tmp", std::process::id()));
        for raw in [
            "\u{feff}中\r\n文\r\n",
            "一\n二\n",
            "三\r四\r",
            "\u{feff}\u{feff}文",
        ] {
            fs::write(&p, raw).unwrap();
            let (s, mark) = read_snapshot(&p).unwrap();
            assert_eq!(encode(&s, mark), raw.as_bytes());
            fs::write(&p, "newer").unwrap();
            assert!(unsafe { write_target(&p, b"old", false, Some(mark)) }.is_err());
            assert_eq!(fs::read(&p).unwrap(), b"newer");
            assert!(!temp.exists());
        }
        fs::write(&temp, "unrelated").unwrap();
        assert!(unsafe { write_target(&p, b"old", false, None) }.is_err());
        assert_eq!(fs::read(&temp).unwrap(), b"unrelated");
        assert_eq!(fs::read(&p).unwrap(), b"newer");
        fs::remove_file(temp).unwrap();
        fs::remove_file(p).unwrap();
        fs::remove_dir(dir).unwrap();
    }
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
            assert!(write_target(&path, b"lost", false, None).is_err());
            write_target(&path, b"", true, None).unwrap();
            assert_eq!(read_snapshot(&path).unwrap().0, "");
            write_target(&path, b"test", false, None).unwrap();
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
            write_target(&path, &bytes, false, Some(mark)).unwrap();
        }
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(mark.bom && mark.crlf);
        let _ = fs::remove_file(path);
        let _ = fs::remove_dir(root);
    }
}
