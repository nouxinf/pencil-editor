# Pencil - project rules

Pencil is a small, fast code editor. It uses Rust and egui (`eframe`).

## Requirements

These rules are mandatory. Add each new requirement the user gives to this list.

1. **Minimal UI.** Keep the UI simple and minimalist. Never add text that is not
   absolutely necessary to tell the user what a UI element does. Use icons and
   symbols before words. A label is allowed only when a symbol cannot explain
   the control.
2. **Fast and performant.** A keystroke must not wait for disk or syntax work.
   Cache what is expensive:
   - Highlighted text layout is cached per document, keyed by a hash of the text.
   - Folder contents load only when the user opens a folder in the tree.
   - Only the visible part of long text is painted (egui virtual layout).
   - The terminal repaints only when new output arrives.
   - A file above 2 MB opens read only and shows only its first 500 lines, read
     with a size limit. The line count is cached, not recounted on each frame.
3. **Cross-platform.** The code must compile for Windows, macOS and Linux. Only
   Windows builds are verified for now. Do not use platform-specific APIs
   without a `cfg` branch for the other platforms.
4. **No AI attribution in commits.** Never add "Generated with ...", co-author
   trailers, or any other AI attribution to commit messages.
5. **Commit and push after each feature.** When a feature is finished and it
   builds, commit it and push it to `origin`.
6. **No special characters as icons.** Never put a character such as a cross,
   an arrow or a dot in the UI to stand for an icon. Use a plain word, or draw
   the icon as a shape with the painter. Plain text must always explain itself.
7. **Big files must not freeze the app.** A file bigger than 2 MB opens read
   only, with the start of the file shown, so a huge file never blocks typing.
   Highlighting stops at 1.5 MB. Never read a big file into memory when only
   a preview is needed.
8. **Rebuild the Windows version after every feature.** Run
   `cargo build --release` when a feature is finished, before the commit. The
   Windows program is `target\release\pencil.exe`.
9. **Release build only.** Every build, run and frame capture uses the release
   program. Pass `--release` to every cargo command that builds or starts
   Pencil. A debug build prints a short note and exits, so a debug program can
   never be the one that runs.
10. **Keep the panel sizes.** Save the width of the file panel and the height of
    the terminal when the user drags an edge. Start the next run with those
    sizes, so a layout the user chose stays.


## Feature list

- Syntax highlighting for every programming and markup language, with
  "intellisense"-like colours (keywords, types, strings, numbers, comments).
  Grammars come from Sublime Text definitions via `syntect`, so every language
  that has a grammar gets highlighting. Extra grammars can be dropped into
  `<config>/syntaxes/*.sublime-syntax` and are loaded on start.
- UI like VSCode but far simpler: tab bar on top, file panel on the left,
  terminal on the bottom, editor in the middle.
- Image preview for binary image files. Other binary files show a short note
  instead of raw bytes.
- Command bar (palette) with a command for every action in the editor.
- Big files: anything above 2 MB opens read only with a preview of the start.
- Adjustable keybinds. Any command can be bound to any key combination, and
  bindings are saved between runs.
- Panel sizes. The file panel width and the terminal height are saved when the
  user drags an edge, and used again on the next start.

## Layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | Entry point, window setup |
| `src/app.rs` | App state, panels, actions |
| `src/commands.rs` | Command list, titles, default keys |
| `src/config.rs` | Settings file, shortcuts, paths |
| `src/editor.rs` | Documents, tabs, text view with line numbers |
| `src/highlight.rs` | syntect grammars, theme, text layout |
| `src/filetree.rs` | Lazy file tree |
| `src/terminal.rs` | Shell process and terminal panel |
| `src/preview.rs` | Image and binary preview |
| `src/palette.rs` | Command bar |
| `src/keybinds.rs` | Keybind editor window |

## Checks

```sh
cargo test
cargo build --release
cargo run --release
```

Always pass `--release`. A plain `cargo build` or `cargo run` makes and starts a
debug program, which stops at once with a note, so it is never useful.
The release build must finish with no warnings and no errors. There is no CI
file and no build script in this repo: cargo is the only build path, and
`target\release\pencil.exe` is the only program.

## Frames for checking the UI

A normal run never touches this. To save one rendered frame and close:

```sh
PENCIL_CAPTURE=target/capture/editor.png ./target/release/pencil.exe src/app.rs
PENCIL_CAPTURE=target/capture/palette.png PENCIL_CAPTURE_SCREEN=palette ./target/release/pencil.exe src/app.rs
PENCIL_CAPTURE=target/capture/keybinds.png PENCIL_CAPTURE_SCREEN=keybinds ./target/release/pencil.exe src/app.rs
```

Build first with `cargo build --release`. The capture needs the release
program, because a debug program does not start.

Look at the PNG files before you trust a claim about how the UI looks.

To watch the layout over many frames of the real window, write the terminal
panel rect of each frame to a file:

```sh
PENCIL_RECT_LOG=target/capture/rects.txt PENCIL_RECT_FRAMES=150 ./target/release/pencil.exe src/app.rs
```

The window closes after the last frame. Each line is: frame, left, top, width,
height. Every line must show the same top and height unless the user drags the
panel edge.

Settings live in `%APPDATA%\Pencil\config.json` on Windows and in
`~/.config/pencil/config.json` on Linux.
