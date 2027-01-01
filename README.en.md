# LeafNote Desktop

Keep project files and personal notes on your Windows desktop. Pin or collapse individual notes, switch entire workspaces, and combine covers, fonts and layouts. The app interface is in Simplified Chinese.

**[Download for Windows x64](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v0.9.41/LeafNote-0.9.41-windows-x64.zip)** · [Release notes and checksums](https://github.com/yunyouren/LeafNote-Desktop/releases/tag/v0.9.41) · [简体中文](README.md)

| Markdown note | Local file tabs |
| --- | --- |
| ![Weekend itinerary with a coastal illustration](docs/screenshots/coast.png) | ![A task list with three Markdown tabs](docs/screenshots/tabs.png) |

## Get started

1. Extract the entire ZIP. Run `轻笺主题版.exe` and keep `外观设置.exe` and `assets` beside it. The portable app needs neither Rust nor Python.
2. Press **Ctrl+N** to create a note, **F2** to rename it and **Ctrl+Enter** to finish editing.
3. Drop a project folder onto a note in reading mode. LeafNote looks for common Markdown files in the project root and `docs/ai`. Switch tabs with **Ctrl+Tab**.
4. Use **Ctrl+E** to customize a note. Try the quadrant, Cornell, weekly planner or Kanban layouts.

![Appearance settings with a live preview](docs/screenshots/appearance.png)

These are native offscreen captures from an isolated test build at 125% scaling with sample text. They exclude desktop compositing.

## Your data

Notes and history are plain text in `%LOCALAPPDATA%\LeafNote2`. Exit and back up this folder before upgrading. Back up linked documents separately. Linked files open in reading mode. Finishing an explicit edit can change the original file. If another editor has changed it, cancel and compare the versions first. Merge concatenates both copies.

## Build and contribute

Use Windows, PowerShell 7, Rust MSVC, Windows SDK and the .NET Framework 4.x compiler. Run `cargo test --locked` and then `./build.ps1`. Keep the full `dist` directory. The optional [theme creator](https://github.com/yunyouren/LeafNote-Desktop/releases/download/v0.9.41/LeafNote-0.9.41-creator.zip) uses Python.

Please use synthetic data in bug reports. See the [engineering guide](ENGINEERING.md) and [MIT license](LICENSE).
