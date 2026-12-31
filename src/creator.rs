// Standalone preview process. Never enter the desktop app's storage or message loop.
use super::*;
use std::io::Write;

pub unsafe fn run() -> Option<()> {
    let args: Vec<_> = std::env::args().collect();
    let [_, source, output, mode, dpi, extra @ ..] = args.as_slice() else {
        return None;
    };
    let mode = mode.parse::<usize>().ok().filter(|m| (4..=6).contains(m))?;
    DPI.set(dpi.parse().ok().filter(|n| (96..=288).contains(n))?);
    let mut style: Style = serde_json::from_slice(&fs::read(source).ok()?).ok()?;
    style.sanitize();
    LoadLibraryW(w!("Msftedit.dll"));
    let cls = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: CLASS,
        ..zeroed()
    };
    if RegisterClassW(&cls) == 0 {
        return None;
    }
    let pages = if let [path] = extra {
        let mut page = panels::Page::parse(&fs::read(path).ok()?)?;
        page.sample();
        vec![page]
    } else {
        vec![]
    };
    let mode = if pages.is_empty() { mode } else { 3 };
    add(Some(Note {
        files: Default::default(),
        group: String::new(),
        group_meta: Default::default(),
        in_workspace: false,
        active: pages.len(),
        pages,
        x: 0,
        y: 0,
        width: 326,
        height: 338,
        text: String::new(),
        top: true,
        fold: false,
        color: 0,
        alpha: 255,
        font: 16,
        style: Some(style),
        todo: false,
        title: String::new(),
        markdown: false,
        smooth_edit: false,
    }));
    let mut frame = vec![0; 8 << 20];
    draw_note(*handles().first()?, Some((mode, &mut frame)));
    if frame[8] != 1 {
        return None;
    }
    let w = u32::from_le_bytes(frame[..4].try_into().ok()?);
    let h = u32::from_le_bytes(frame[4..8].try_into().ok()?);
    fs::File::create_new(output)
        .ok()?
        .write_all(&frame[..12 + (w * h * 4) as usize])
        .ok()
}
