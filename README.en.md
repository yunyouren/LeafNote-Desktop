# LeafNote Desktop

Keep project documents and personal notes on your Windows desktop. Pin or collapse individual notes, switch workspaces, and mix covers, fonts and layouts. The app interface is in Simplified Chinese.

**[Download for Windows x64](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v1.0.0/LeafNote-1.0.0-windows-x64.zip)** · [Release notes and checksums](https://github.com/yunyouren/LeafNote-Desktop/releases/tag/v1.0.0) · [简体中文](README.md)

| A note with a cover | Manage notes across workspaces |
| --- | --- |
| ![Weekend itinerary with a coastal illustration](docs/screenshots/coast.png) | ![Search, group filters and individual visibility controls](docs/screenshots/manager.png) |

## Get started

1. Extract the entire ZIP. Run `轻笺主题版.exe` and keep `外观设置.exe` and `assets` beside it. The portable app needs neither Rust nor Python. These binaries are unsigned. Check the ZIP against the SHA-256 manifest on the release page.
2. Press **Ctrl+N** to create a note, **F2** to rename it and **Ctrl+Enter** to finish editing.
3. Group notes from the context menu and switch workspaces from the tray. The note manager can search across workspaces and move all matches, including those on other pages.

## Work with local Markdown files

Drop files or a project folder onto a note in reading mode. LeafNote looks for common Markdown files in the project root and `docs/ai`. Cycle through tabs with **Ctrl+Tab** and **Ctrl+Shift+Tab**. A note can link up to 32 local UTF-8 documents of up to 512 KiB each.

| Read a linked document | Edit its Markdown source |
| --- | --- |
| ![A task list with three Markdown tabs](docs/screenshots/tabs.png) | ![Editing the same document with Save, Save As and status controls](docs/screenshots/editor.png) |

- Files open in reading mode. Enable the read-only lock if you only need a reference.
- After selecting Edit (编辑), press **Ctrl+S** to write to the original. Finishing an edit, switching tabs or exiting can also write changes.
- **Ctrl+Shift+S** saves a copy and keeps the original linked. To keep just the copy, press **Esc** and confirm discarding the edit after the copy is saved.
- If another editor has changed the file, Cancel is the default. Compare the versions first. Merge appends the entire local draft to the external file, so you may need to remove duplicate sections. If saving fails, keep the editor open and retry or save a copy.

## Customize each note

Press **Ctrl+E** to preview paper colors, corners, opacity and shadows. Lock individual components before applying another style. Layouts include quadrants, Cornell notes, a weekly planner and Kanban.

![Appearance settings with a live preview](docs/screenshots/appearance.png)

These images show native drawing buffers and WinForms controls from an isolated v1.0.0 build at 125% scaling with sample text. They exclude desktop compositing. Real IME candidate selection, manual mouse dragging and physical mixed-DPI displays remain untested.

## Upgrading and protecting your data

Save and exit from the tray. Back up the entire `%LOCALAPPDATA%\LeafNote2` folder and back up linked Markdown files separately. Extract the new package into a new folder. Keep the old program and backup for rollback. Older versions may drop newer fields when saving.

Notes, history and deleted notes are stored locally in plain text. Shared exports omit linked files. Please use synthetic data in bug reports.

## Build and contribute

Use Windows, PowerShell 7, Rust MSVC, Windows SDK and the .NET Framework 4.x compiler. Run `cargo test --locked` and then `./build.ps1`. Keep the full `dist` directory. The optional [theme creator](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v1.0.0/LeafNote-1.0.0-creator.zip) uses Python.

See the [engineering guide](ENGINEERING.md), [test results](docs/ai/PLAN.md) and [MIT license](LICENSE).
