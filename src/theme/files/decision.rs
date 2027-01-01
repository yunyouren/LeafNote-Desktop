//! Native modal decisions with keyboard navigation and a safe default.
use super::*;

pub(super) const MERGE: i32 = 101;
pub(super) const REPLACE: i32 = 102;
pub(super) const DISCARD: i32 = 103;

unsafe extern "system" fn dialog(h: HWND, msg: u32, w: usize, _: isize) -> isize {
    match msg {
        WM_INITDIALOG => {
            let button = GetDlgItem(h, IDCANCEL);
            if button.is_null() {
                EndDialog(h, IDCANCEL as isize);
            } else {
                SendMessageW(h, DM_SETDEFID, IDCANCEL as usize, 0);
                SetFocus(button);
            }
            0
        }
        WM_COMMAND if matches!(w as i32, IDCANCEL | MERGE | REPLACE | DISCARD) => {
            EndDialog(h, w as isize);
            1
        }
        WM_CLOSE => {
            EndDialog(h, IDCANCEL as isize);
            1
        }
        _ => 0,
    }
}

// Standard DLGTEMPLATE followed by DWORD-aligned DLGITEMTEMPLATEs.
// Dialog units follow the selected UI font at the current DPI.
fn template(file: &str, conflict: bool) -> Vec<u32> {
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_MODALFRAME | DS_CENTER) as u32;
    let mut v = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        if conflict { 4 } else { 3 },
        0,
        0,
        290,
        98,
        0,
        0,
    ];
    v.extend(wide(if conflict {
        "轻笺 · 文件已被外部修改"
    } else {
        "轻笺 · 放弃文件编辑"
    }));
    v.push(10);
    v.extend(wide("Microsoft YaHei UI"));
    let mut item = |kind: u16, flags: u32, id: i32, x, y, width, height, text: &str| {
        if v.len() % 2 != 0 {
            v.push(0);
        }
        let style = WS_VISIBLE | WS_CHILD | flags;
        v.extend([
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            x,
            y,
            width,
            height,
            id as u16,
            0xffff,
            kind,
        ]);
        v.extend(wide(text));
        v.push(0);
    };
    let title: String = file.chars().take(36).collect();
    let message = if conflict {
        format!("{title}\n合并会保留外部内容，并在末尾追加你的整份编辑。\n覆盖会替换外部内容。取消可返回继续编辑。")
    } else {
        format!("{title}\n放弃后将重新读取原文件，未保存的编辑会丢失。\n已另存的副本不受影响。")
    };
    const NO_PREFIX: u32 = 0x80;
    item(0x82, NO_PREFIX, -1, 12, 9, 266, 54, &message);
    if conflict {
        item(0x80, WS_TABSTOP, MERGE, 12, 68, 85, 21, "合并保存(&M)");
        item(0x80, WS_TABSTOP, REPLACE, 103, 68, 85, 21, "覆盖原件(&O)");
    } else {
        item(0x80, WS_TABSTOP, DISCARD, 103, 68, 85, 21, "放弃更改(&D)");
    }
    item(
        0x80,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        IDCANCEL,
        194,
        68,
        84,
        21,
        "取消",
    );
    v.push(0);
    v.chunks_exact(2)
        .map(|p| u32::from(p[0]) | (u32::from(p[1]) << 16))
        .collect()
}

pub(super) unsafe fn ask(h: HWND, path: &Path, conflict: bool) -> i32 {
    let data = template(name(path), conflict);
    DialogBoxIndirectParamW(
        GetModuleHandleW(null()),
        data.as_ptr().cast(),
        h,
        Some(dialog),
        0,
    ) as i32
}
