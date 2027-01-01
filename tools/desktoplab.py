"""Native integration tests. Invoked only by qa.ps1 in an isolated build.

No desktop switch, global input injection or desktop capture. Every target
belongs to an isolated process on the non-input desktop we create here.
"""
import ctypes as c
from ctypes import wintypes as w
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import stat
import sys
import time
import uuid


U = c.WinDLL("user32", use_last_error=True)
K = c.WinDLL("kernel32", use_last_error=True)
P, H, I, D, S = c.c_void_p, w.HANDLE, c.c_int, w.DWORD, w.LPCWSTR
APP = 0x8000


def api(dll, name, result, *args):
    proc = getattr(dll, name)
    proc.argtypes, proc.restype = args, result
    return proc


def require(ok, reason):
    if not ok:
        raise AssertionError(reason)
    print("PASS", reason, flush=True)


def until(read, reason, timeout=7):
    limit = time.monotonic() + timeout
    while time.monotonic() < limit:
        value = read()
        if value:
            return value
        time.sleep(0.025)
    raise TimeoutError(reason)


class Startup(c.Structure):
    _fields_ = [("cb", D), ("reserved", P), ("desktop", S), ("title", S),
                ("unused", D * 8), ("show", w.WORD), ("padding", w.WORD),
                ("reserved2", P), ("stdin", H), ("stdout", H), ("stderr", H)]


class ProcessInfo(c.Structure):
    _fields_ = [("process", H), ("thread", H), ("pid", D), ("tid", D)]


class GuiInfo(c.Structure):
    _fields_ = [("cb", D), ("flags", D), ("active", H), ("focus", H),
                ("other", H * 4), ("caret", w.RECT)]


create_desktop = api(U, "CreateDesktopW", H, S, S, P, D, D, P)
close_desktop = api(U, "CloseDesktop", I, H)
set_desktop = api(U, "SetThreadDesktop", I, H)
get_desktop = api(U, "GetThreadDesktop", H, D)
input_desktop = api(U, "OpenInputDesktop", H, D, I, D)
object_info = api(U, "GetUserObjectInformationW", I, H, I, P, D, P)
create_process = api(K, "CreateProcessW", I, S, P, P, P, I, D, P, S, P, P)
wait = api(K, "WaitForSingleObject", D, H, D)
close_handle = api(K, "CloseHandle", I, H)
visible = api(U, "IsWindowVisible", I, H)
window = api(U, "IsWindow", I, H)
child = api(U, "GetWindow", H, H, w.UINT)
get_rect = api(U, "GetWindowRect", I, H, P)
get_id = api(U, "GetWindowThreadProcessId", D, H, P)
get_class = api(U, "GetClassNameW", I, H, P, I)
lookup = api(U, "FindWindowW", H, S, S)
gui_info = api(U, "GetGUIThreadInfo", I, D, P)
dpi = api(U, "GetDpiForWindow", w.UINT, H)
control_id = api(U, "GetDlgCtrlID", I, H)
dlg_item = api(U, "GetDlgItem", H, H, I)
send_timeout = api(U, "SendMessageTimeoutW", H, H, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, P)
post_message = api(U, "PostMessageW", I, H, w.UINT, w.WPARAM, w.LPARAM)
move = api(U, "SetWindowPos", I, H, H, I, I, I, I, w.UINT)


def desktop_name(handle):
    name = c.create_unicode_buffer(256)
    if not object_info(handle, 2, name, c.sizeof(name), None):
        raise c.WinError(c.get_last_error())
    return name.value


def input_name():
    handle = input_desktop(0, False, 1)
    if not handle:
        raise c.WinError(c.get_last_error())
    try:
        return desktop_name(handle)
    finally:
        close_desktop(handle)


@contextmanager
def isolated_desktop():
    api(U, "SetProcessDpiAwarenessContext", I, H)(-4)
    tid = K.GetCurrentThreadId()
    original = get_desktop(tid)
    name = "LeafNote-" + uuid.uuid4().hex
    handle = create_desktop(name, None, None, 0, 0x1FF, None)
    if not handle:
        raise c.WinError(c.get_last_error())
    try:
        if not set_desktop(handle):
            raise c.WinError(c.get_last_error())
        require(desktop_name(get_desktop(tid)) == name != input_name(), "isolated non-input desktop")
        yield name
        require(input_name() != name, "test desktop stayed in the background")
    finally:
        set_desktop(original)
        close_desktop(handle)


def send(hwnd, message, wp=0, lp=0):
    result = c.c_ssize_t()
    if not hwnd or not send_timeout(hwnd, message, wp, lp, 3, 9000, c.byref(result)):
        raise RuntimeError(f"no reply for {message:#x} on test window {hwnd}")
    return result.value


def post(hwnd, message, wp=0, lp=0):
    if not hwnd or not post_message(hwnd, message, wp, lp):
        raise RuntimeError(f"post failed for {message:#x}")


def pid(hwnd):
    out = D()
    get_id(hwnd, c.byref(out))
    return out.value


def kind(hwnd):
    name = c.create_unicode_buffer(160)
    get_class(hwnd, name, len(name))
    return name.value


def bounds(hwnd):
    r = w.RECT()
    if not get_rect(hwnd, c.byref(r)):
        raise RuntimeError("missing test window")
    return r.left, r.top, r.right - r.left, r.bottom - r.top


def focus(hwnd):
    state = GuiInfo()
    state.cb = c.sizeof(state)
    if not gui_info(get_id(hwnd, None), c.byref(state)):
        raise c.WinError(c.get_last_error())
    return state.focus


class App:
    def __init__(self, run, token, desktop):
        self.run = run
        self.data = run / "LeafNote2"
        self.notes = self.data / "notes.json"
        self.desktop = desktop
        self.cls = "LeafNote.QA." + token
        self.host = None

    @contextmanager
    def session(self):
        start, proc = Startup(), ProcessInfo()
        start.cb, start.desktop = c.sizeof(start), self.desktop
        exe = self.run / "LeafNote.exe"
        if not create_process(str(exe), None, None, None, False, 0x08000000, None,
                              str(self.run), c.byref(start), c.byref(proc)):
            raise c.WinError(c.get_last_error())
        close_handle(proc.thread)
        self.host = None
        try:
            self.pid = proc.pid
            self.host = until(lambda: lookup(self.cls, "LeafNoteHost"), "QA host")
            require(pid(self.host) == self.pid and get_id(self.host, None) == proc.tid and self.host in windows(),
                    "host process and desktop identity")
            self.note = until(lambda: send(self.host, APP, 595), "first note")
            self.editor = child(self.note, 5)
            require(pid(self.note) == self.pid and visible(self.note) and
                    "richedit" in kind(self.editor).lower(), "visible note with native RichEdit")
            self.zoom = dpi(self.note) / 96
            yield self
            if wait(proc.process, 0) != 0:
                post(self.host, APP, 7)
                until(lambda: wait(proc.process, 0) == 0, "normal save and exit")
            code = D()
            require(api(K, "GetExitCodeProcess", I, H, P)(proc.process, c.byref(code)) and not code.value,
                    "save barrier and clean exit")
        finally:
            # This handle is returned by our own CreateProcess call. Never
            # stop a process found by name, title, or PID.
            if wait(proc.process, 0) != 0:
                if self.host and pid(self.host) == proc.pid:
                    post_message(self.host, APP, 7, 0)
                if wait(proc.process, 1200) != 0:
                    api(K, "TerminateProcess", I, H, w.UINT)(proc.process, 1)
                    wait(proc.process, 3000)
            close_handle(proc.process)

    def probe(self, op):
        return send(self.host, APP, op, self.note)

    def key(self, hwnd, key, mods=0):
        if send(self.host, APP, 590, mods) != 1:
            raise RuntimeError("test modifiers unavailable")
        post(hwnd, 0x100, key, 1)
        post(hwnd, 0x101, key, 0xC0000001)
        post(self.host, APP, 590, 0)

    def edit(self):
        until(lambda: self.probe(594), "document load")
        x, y = bounds(self.note)[2] - round(65*self.zoom), round(51*self.zoom)
        click(self.note, x, y)
        until(lambda: visible(self.editor) and focus(self.note) == self.editor, "edit and focus")
        return self.editor

    def warning(self, fragment):
        dlg = self.dialog()
        until(lambda: any(fragment in text(b) for b in windows(dlg) if kind(b) == "Static"),
              "expected warning " + fragment)
        button, = [b for b in windows(dlg) if visible(b) and kind(b) == "Button"]
        post(button, 0xF5)
        until(lambda: not window(dlg), "dismiss warning")

    def dialog(self):
        return until(lambda: next((h for h in windows() if visible(h) and
                                  pid(h) == self.pid and kind(h) == "#32770"), 0), "native dialog")

    def choose_file(self, path=None):
        picker = self.dialog()
        if path is None:
            cancel = until(lambda: dlg_item(picker, 2), "system Cancel")
            post(cancel, 0xF5)
        else:
            field = until(lambda: next((b for b in windows(picker) if visible(b)
                          and kind(b) == "Edit" and b == focus(picker)
                          and control_id(b) in (1001, 0x47C, 0x480)), 0), "system filename field")
            set_text(field, str(path))
            post(dlg_item(picker, 1), 0xF5)
        until(lambda: not window(picker), "close system file picker")

    def decide(self, ident, enter=False):
        dlg = self.dialog()
        button = until(lambda: dlg_item(dlg, ident), f"decision button {ident}")
        cancel = dlg_item(dlg, 2)
        until(lambda: focus(dlg) == cancel, "focus starts on Cancel")
        require(send(dlg, 0x400) & 0xFFFF == 2, "Cancel is the default decision")
        if enter:
            post(cancel, 0x100, 13, 1)
        else:
            post(button, 0xF5)
        until(lambda: not window(dlg), "close modal decision")


def windows(parent=None):
    handles = []
    callback = c.WINFUNCTYPE(I, H, w.LPARAM)

    @callback
    def record(hwnd, _):
        handles.append(hwnd)
        return 1

    if parent:
        api(U, "EnumChildWindows", I, H, callback, w.LPARAM)(parent, record, 0)
    else:
        desk = get_desktop(K.GetCurrentThreadId())
        api(U, "EnumDesktopWindows", I, H, callback, w.LPARAM)(desk, record, 0)
    return handles


def text(hwnd):
    buff = c.create_unicode_buffer(8192)
    send(hwnd, 0x0D, len(buff), c.addressof(buff))
    return buff.value


def set_text(hwnd, value):
    buff = c.create_unicode_buffer(value)
    if not send(hwnd, 0x0C, 0, c.addressof(buff)):
        raise RuntimeError("WM_SETTEXT failed")


def click(hwnd, x=None, y=None):
    if x is None:
        _, _, width, height = bounds(hwnd)
        x, y = width // 2, height // 2
    point = x | y << 16
    post(hwnd, 0x201, 1, point)
    post(hwnd, 0x202, 0, point)


def screens():
    result = []
    callback = c.WINFUNCTYPE(I, H, H, c.POINTER(w.RECT), w.LPARAM)

    @callback
    def monitor(handle, dc, rect, _):
        r = rect.contents
        result.append((r.left, r.top, r.right-r.left, r.bottom-r.top))
        return 1

    if not api(U, "EnumDisplayMonitors", I, H, P, callback, w.LPARAM)(None, None, monitor, 0):
        raise c.WinError(c.get_last_error())
    return result


def move_editor(a, frame):
    initial = bounds(a.note)
    displays = screens()
    for left, top, width, height in displays:
        x = left + (width-initial[2])//2
        y = top + (height-initial[3])//2
        if not move(a.note, None, x, y, initial[2], initial[3], 0x14):
            raise c.WinError(c.get_last_error())
        until(lambda: bounds(a.note) == bounds(frame), "perimeter tracks monitor change")
        x, y, dw, dh = bounds(a.note)
        require(left <= x and top <= y and x+dw <= left+width and y+dh <= top+height and visible(frame),
                f"editor and frame on monitor {width}x{height} at {dpi(a.note)} DPI")
    for offset in (40, 0):
        x, y, dw, dh = initial
        move(a.note, None, x, y, dw + offset, dh + offset, 0x14)
        until(lambda: bounds(a.note) == bounds(frame) == (x, y, dw + offset, dh + offset),
              "resized frame geometry")
    require(focus(a.note) == a.editor, "resize and return preserve focus")


def studio(a, apply):
    a.key(a.note, 69, 1)
    form = until(lambda: next((h for h in windows() if visible(h) and
                              kind(h).startswith("WindowsForms10.") and "设置中心" in text(h)), 0),
                 "settings window on the QA desktop", 12)
    process = pid(form)
    require(process != a.pid and "合成验收" in text(form), "settings bind to the synthetic note")

    def button(label):
        return until(lambda: next((b for b in windows(form) if visible(b) and
                                  "BUTTON" in kind(b).upper() and text(b) == label), 0),
                     "native settings button " + label)

    try:
        old = button("轻柔")
        click(old)
        until(lambda: not window(old), "shadow updates the preview")
        click(button("应用到此便签" if apply else "取消"))
        until(lambda: not window(form), "closing settings")
        time.sleep(0.2)
        values = json.loads(a.notes.read_text("utf-8"))[0]
        require(values["style"]["depth"] == (1 if apply else 2) and values["text"] == "原便签",
                "apply persists just the previewed style" if apply else "cancel leaves the original style")
    finally:
        if window(form) and pid(form) == process:
            post_message(form, 0x10, 0, 0)


def frame_cycles(a):
    probe = api(U, "GetGuiResources", D, H, D)
    process = api(K, "OpenProcess", H, D, I, D)(0x400, 0, a.pid)
    if not process:
        raise c.WinError(c.get_last_error())
    try:
        samples = []
        for i in range(1, 81):
            a.edit()
            frame = a.probe(592)
            if not frame or bounds(frame) != bounds(a.note):
                raise AssertionError("missing or detached frame")
            a.key(a.editor, 83, 1)
            until(lambda: not window(frame) and not visible(a.editor), "clear frame on exit")
            if i % 10 == 0:
                # Text Services and the IME allocate helper windows on first
                # focus. Compare equal settled intervals after 30 warm-ups.
                time.sleep(0.6)
                samples.append((probe(process, 0), probe(process, 1)))
        print("GUI counts at start and during warm-up", samples[:2], flush=True)
        settled = samples[2:]
        require(min(settled[0]) > 0 and all(b <= start for start, b in zip(settled[0], settled[-1])),
                f"50 edit/read cycles after warm-up, GDI and USER counts {settled}")
    finally:
        close_handle(process)


def legacy_upgrade(a):
    # Serialized fields shared with the older 0.6.x program, with no
    # workspace, section, linked-file or component metadata.
    old = [dict(x=120+i*56, y=90+i*54, width=456, height=320, text=f"合成样本 {i}\r\n第二行",
                top=i%2 == 0, fold=i == 2, color=i, alpha=255, font=16,
                title=f"旧版样本 {i}", todo=i == 3, markdown=i == 1,
                style=None if i == 3 else dict(kind=0, bg=0xfff1bd, ink=0x252934,
                                              size=16, bar=38, radius=10, depth=1))
           for i in range(4)]
    a.notes.write_text(json.dumps(old), "utf-8")
    with a.session():
        notes = [h for h in windows() if kind(h) == a.cls and pid(h) == a.pid and visible(h)]
        require(len(notes) == 4, "four legacy windows restored")
        require(sorted(bounds(h)[:2] for h in notes) == sorted((n["x"], n["y"]) for n in old),
                "legacy positions preserved")
    saved = json.loads(a.notes.read_text("utf-8"))
    keys = ("text", "title", "todo", "markdown", "top", "fold", "width", "height")
    require(len(saved) == len(old) and all(n[k] == ref[k] for n, ref in zip(saved, old) for k in keys),
            "legacy content, modes and dimensions round-trip")
    with a.session():
        h = a.note
        a.key(h, 113)
        title = until(lambda: next((b for b in windows(h) if kind(b) == "Edit" and visible(b)), 0),
                      "title edit")
        frame = a.probe(592)
        require(visible(frame) and focus(h) == title, "F2 opens the framed title editor")
        set_text(title, "不应写入")
        a.key(title, 27)
        until(lambda: not window(title) and not window(frame), "cancel title")
        a.key(h, 113)
        title = until(lambda: next((b for b in windows(h) if kind(b) == "Edit" and visible(b)), 0),
                      "title re-entry")
        require(text(title) == old[0]["title"], "Escape cancels title edits")
        set_text(title, "新标题")
        a.key(title, 13)
        until(lambda: not window(title), "save title")
        click(h, 45, 95)
        until(lambda: visible(a.editor) and focus(h) == a.editor, "note text edit")
        set_text(a.editor, "本地正文\r\n修改后")
        a.key(a.editor, 13, 1)
        until(lambda: not visible(a.editor), "finish local edit")
    saved = json.loads(a.notes.read_text("utf-8"))
    require(saved[0]["text"].splitlines() == ["本地正文", "修改后"] and saved[0]["title"] == "新标题"
            and all(a["text"] == b["text"] for a,b in zip(saved[1:],old[1:])),
            "editing the first note does not change the other three")


def read_only_refresh(a, path):
    until(lambda: a.probe(594), "reader startup")
    require(not a.probe(596), "linked document is initially writable")
    path.chmod(stat.S_IREAD)
    try:
        until(lambda: a.probe(596), "attribute-only read lock", 10)
    finally:
        path.chmod(stat.S_IWRITE)
    until(lambda: not a.probe(596), "attribute-only unlock", 10)
    require(a.probe(594), "reader detects read-only changes without a content edit or tab switch")


def exercise(a):
    a.data.mkdir()
    project = a.data / "项目"
    project.mkdir()
    todo, done = project / "TODO.md", project / "DONE.md"
    raw = "第一行\r\n第二行".encode("utf-8-sig")
    todo.write_bytes(raw)
    done.write_text("记录完成", "utf-8")
    note = dict(x=70, y=80, width=650, height=440, text="原便签", title="合成验收",
                top=True, fold=False, color=0, alpha=255, font=16, todo=False, markdown=False,
                files=dict(paths=[str(todo), str(done)], selected=0),
                style=dict(kind=0, bg=0xfff9ef, ink=0x262334, size=16, bar=38, radius=17, depth=2))
    a.notes.write_text(json.dumps([note]), "utf-8")
    with a.session():
        h = a.note
        read_only_refresh(a, todo)
        e = a.edit()
        require(text(e).splitlines() == ["第一行", "第二行"], "BOM and CRLF in native editor")
        frame = a.probe(592)
        require(frame and visible(frame) and bounds(frame) == bounds(h), "visible editing outline")
        move_editor(a, frame)
        send(a.host, APP, 5)
        until(lambda: not visible(h) and not window(frame), "hide and release frame")
        send(a.host, APP, 4)
        frame = until(lambda: a.probe(592), "restore frame")
        require(visible(frame) and visible(e) and bounds(frame) == bounds(h),
                "show restores editing frame after hiding")
        send(e, 0x10D)
        require(send(a.host, APP, 591, e), "IME composition start")
        a.key(e, 83, 1)
        time.sleep(.12)
        require(visible(e) and todo.read_bytes() == raw, "composition does not invoke Ctrl+S")
        send(e, 0x10E)
        require(not send(a.host, APP, 591, e) and focus(h) == e, "IME composition end and focus")
        local = "本地改动\r\n中文内容"
        set_text(e, local)
        stamp = todo.stat()
        todo.write_bytes("外部一\r\n外部二".encode("utf-8-sig"))
        os.utime(todo, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        remote = todo.read_bytes()
        require(len(raw) == len(remote) and todo.stat().st_mtime_ns == stamp.st_mtime_ns,
                "different bytes have identical length and timestamp")
        a.key(e, 83, 1)
        a.decide(2, enter=True)
        require(visible(e) and text(e) == local and todo.read_bytes() == remote,
                "Enter cancels conflict and preserves both versions")
        post(a.host, APP, 7)
        a.decide(2)
        require(window(h) and visible(e) and todo.read_bytes() == remote and text(e) == local,
                "cancel during exit prevents shutdown and keeps both versions")
        a.key(e, 9, 1)
        a.decide(2)
        require(a.probe(593) == 0 and visible(e) and text(e) == local,
                "cancel during tab change keeps the original tab and editor")
        a.key(e, 83, 1)
        a.decide(101)
        until(lambda: not visible(e) and not window(frame), "merge saved and frame released")
        merged = todo.read_bytes()
        require(merged.startswith(remote) and merged.endswith(local.encode()) and
                b"<!-- " in merged and not window(frame), "merge, CRLF and frame disposal")
        a.key(h, 9, 1)
        until(lambda: a.probe(593) == 1, "next tab")
        a.edit()
        require(text(e) == "记录完成", "Ctrl+Tab switches to the other file")
        set_text(e, "覆盖内容")
        stamp = done.stat()
        os.utime(done, ns=(stamp.st_atime_ns, stamp.st_mtime_ns + 5_000_000_000))
        a.key(e, 83, 1)
        a.decide(2, enter=True)
        require(visible(e) and text(e) == "覆盖内容" and done.read_text("utf-8") == "记录完成",
                "timestamp-only conflict retains the draft and the original")
        done.write_text("外部改写", "utf-8")
        a.key(e, 83, 1)
        a.decide(102)
        until(lambda: not visible(e), "overwrite saved")
        require(done.read_text("utf-8") == "覆盖内容", "deliberate overwrite")
        a.edit()
        set_text(e, "要保留的内容")
        open_file = api(K, "CreateFileW", H, S, D, D, P, D, D, H)
        hold = open_file(str(done), 0x80000000, 3, None, 3, 0, None)
        if hold == H(-1).value:
            raise c.WinError(c.get_last_error())
        try:
            a.key(e, 83, 1)
            a.warning("无法替换")
            require(visible(e) and text(e) == "要保留的内容" and done.read_text("utf-8") == "覆盖内容"
                    and not list(project.glob("*.tmp")), "file in use retains draft and cleans temporary file")
        finally:
            close_handle(hold)
        done.chmod(stat.S_IREAD)
        try:
            a.key(e, 83, 1)
            a.warning("只读")
            require(visible(e) and text(e) == "要保留的内容" and done.read_text("utf-8") == "覆盖内容",
                    "a file made read-only during editing keeps both versions")
        finally:
            done.chmod(stat.S_IWRITE)
        copy = project / "另存副本.md"
        a.key(e, 83, 3)
        a.choose_file()
        require(text(e) == "要保留的内容" and not copy.exists(), "cancel Save As keeps the draft")
        click(h, bounds(h)[2] - round(65*a.zoom), round(51*a.zoom))
        a.choose_file(copy)
        until(copy.is_file, "system Save As")
        require(copy.read_text("utf-8") == text(e) == "要保留的内容"
                and done.read_text("utf-8") == "覆盖内容" and a.probe(593) == 1,
                "Save As writes a copy without retargeting or editing the source")
        a.key(e, 27)
        a.decide(2)
        require(visible(e) and text(e) == "要保留的内容", "cancel discard")
        a.key(e, 27)
        a.decide(103)
        until(lambda: not visible(e), "discard changes")
        require(done.read_text("utf-8") == "覆盖内容", "discard left original file intact")
    saved = json.loads(a.notes.read_text("utf-8"))[0]
    require(saved["text"] == "原便签" and saved["files"]["selected"] == 1,
            "local note and last file are persisted separately")
    with a.session():
        require(text(a.edit()) == "覆盖内容", "restart restores the last document")
        a.key(a.editor, 83, 1)
        until(lambda: not visible(a.editor), "clean editor exits on save")
        # Real native editor use, including WM_UNDO and keyboard completion.
        a.edit()
        send(a.editor, 0xB1, 0, -1)
        draft = c.create_unicode_buffer("可撤销的内容")
        send(a.editor, 0xC2, 1, c.addressof(draft))
        require(text(a.editor) == draft.value and send(a.editor, 0x304) and text(a.editor) == "覆盖内容",
                "native text replacement and undo")
        a.key(a.editor, 13, 1)
        until(lambda: not visible(a.editor) and not a.probe(592), "Ctrl+Enter and release")
        studio(a, False)
        studio(a, True)
    with a.session():
        require(json.loads(a.notes.read_text("utf-8"))[0]["style"]["depth"] == 1,
                "restart retains the applied style")
        frame_cycles(a)
        require(done.read_text("utf-8") == "覆盖内容" and todo.read_bytes() == merged,
                "repeated unchanged edits preserve both files")
        extra = project / "项目 说明.markdown"
        extra.write_text("新关联", "utf-8")
        plus = bounds(a.note)[2] - round(21*a.zoom), round(51*a.zoom)
        click(a.note, *plus)
        a.choose_file()
        require(a.probe(593) == 1 and not visible(a.editor), "cancel Open keeps the prior document")
        click(a.note, *plus)
        a.choose_file(extra)
        until(lambda: a.probe(593) == 2 and a.probe(594), "attach a file through the plus button")
        require(text(a.edit()) == "新关联", "native Open handles spaces and Chinese filenames")
        a.key(a.editor, 83, 1)
        until(lambda: not visible(a.editor), "finish reading linked file")
    saved = json.loads(a.notes.read_text("utf-8"))[0]
    require(saved["text"] == "原便签" and saved["files"]["selected"] == 2
            and list(map(Path, saved["files"]["paths"])) == [todo, done, extra],
            "selected document and original note survive a native Open")


def main():
    run, token = Path(sys.argv[1]).resolve(), sys.argv[2]
    if not re.fullmatch("[0-9a-f]{32}", token) or run.name != token:
        raise ValueError("expected a unique QA stage")
    if ("LeafNote.QA." + token).encode("utf-16-le") not in (run / "LeafNote.exe").read_bytes():
        raise ValueError("not an isolated build")
    os.environ.update(LEAF_QA=token, LEAF_QA_ROOT=str(run), LOCALAPPDATA=str(run), APPDATA=str(run))
    with isolated_desktop() as desktop:
        app = App(run, token, desktop)
        if sys.argv[3:] == ["--preview"]:
            with app.session():
                result = send(app.note, APP, 515)
                require(result == 1, f"split preview invalidation on a visible HWND ({result})")
        else:
            exercise(app)
            legacy_upgrade(app)


if __name__ == "__main__":
    main()
