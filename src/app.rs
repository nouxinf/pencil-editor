use std::path::PathBuf;

use eframe::egui::{self, Key, Vec2};

use crate::{
    capture::{Capture, RectLog},
    commands::Cmd,
    config::{self, Config, Shortcut},
    editor::{self, Doc},
    filetree::FileTree,
    highlight::Highlighter,
    keybinds,
    palette::Palette,
    terminal::Terminal,
};

pub struct Pencil {
    files: FileTree,
    docs: Vec<Doc>,
    active: usize,
    hl: Highlighter,
    cfg: Config,
    binds: Vec<(Cmd, Option<Shortcut>)>,
    /// Commands to run after the UI pass. `true` means a key press started it.
    pending: Vec<(Cmd, bool)>,
    /// Command that waits for the user to press its new key combination.
    recording: Option<Cmd>,
    term: Terminal,
    palette: Palette,
    keybinds_open: bool,
    /// Set only when `PENCIL_CAPTURE` names a PNG file.
    capture: Option<Capture>,
    /// Set only when `PENCIL_RECT_LOG` names a file.
    rect_log: Option<RectLog>,
    /// Rect of the terminal panel in the last frame.
    terminal_rect: egui::Rect,
    /// Rect of the file panel in the last frame.
    files_rect: egui::Rect,
}

impl Pencil {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        Self::build(&cc.egui_ctx, path)
    }

    /// Build the app from a plain egui context, so a test can drive it without
    /// a window. `new` calls this, and so does the layout test.
    fn build(ctx: &egui::Context, path: Option<PathBuf>) -> Self {
        Self::build_cfg(ctx, path, Config::load())
    }

    /// Build with a given settings set. A test uses this to start the app again
    /// with the sizes it just saved.
    fn build_cfg(ctx: &egui::Context, path: Option<PathBuf>, cfg: Config) -> Self {
        ctx.set_visuals(egui::Visuals::dark());

        let binds = cfg.binds.clone();
        let hl = Highlighter::new(ctx, cfg.font_size);

        let mut files = FileTree::new();
        let mut start_file = None;
        match path {
            Some(path) if path.is_dir() => files.set_root(path),
            Some(path) => {
                if let Some(parent) = path.parent() {
                    files.set_root(parent.to_path_buf());
                }
                start_file = Some(path);
            }
            None => {
                if let Some(root) = cfg.last_root.clone() {
                    if root.is_dir() {
                        files.set_root(root);
                    }
                }
            }
        }

        let term = Terminal::new(files.root(), ctx);
        let mut app = Self {
            files,
            docs: Vec::new(),
            active: 0,
            hl,
            cfg,
            binds,
            pending: Vec::new(),
            recording: None,
            term,
            palette: Palette::new(),
            keybinds_open: false,
            capture: Capture::from_env(),
            rect_log: RectLog::from_env(),
            terminal_rect: egui::Rect::NOTHING,
            files_rect: egui::Rect::NOTHING,
        };
        if let Some(path) = start_file {
            app.open_doc(ctx, path);
        }
        app
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        if self.palette.open && self.recording.is_none() {
            return;
        }
        let pressed = pressed_keys(ctx);

        if let Some(cmd) = self.recording {
            if let Some((key, modifiers)) = pressed.into_iter().next() {
                ctx.input_mut(|input| {
                    input.consume_key(modifiers, key);
                });
                if key == Key::Escape && !modifiers.command {
                    self.recording = None;
                } else {
                    self.assign(cmd, Some(shortcut_of(key, modifiers)));
                    self.recording = None;
                }
            }
            return;
        }

        for (key, modifiers) in pressed {
            let mut matched = None;
            for (cmd, bind) in &self.binds {
                if bind.is_some_and(|bind| bind.matches(key, &modifiers)) {
                    matched = Some(*cmd);
                    break;
                }
            }
            let Some(cmd) = matched else { continue };
            if !cmd.is_text_edit() {
                ctx.input_mut(|input| {
                    input.consume_key(modifiers, key);
                });
            }
            self.pending.push((cmd, true));
        }
    }

    fn assign(&mut self, cmd: Cmd, shortcut: Option<Shortcut>) {
        // One key combination drives one command.
        if let Some(combo) = shortcut {
            for (other, bind) in &mut self.binds {
                if *other != cmd && *bind == Some(combo) {
                    *bind = None;
                }
            }
        }
        config::bind_command(&mut self.binds, cmd, shortcut);
        self.cfg.binds = self.binds.clone();
        self.cfg.save();
    }

    fn run_pending(&mut self, ctx: &egui::Context) {
        let pending = std::mem::take(&mut self.pending);
        for (cmd, from_key) in pending {
            self.run(cmd, from_key, ctx);
        }
        if !self.pending.is_empty() {
            self.run_pending(ctx);
        }
    }

    fn run(&mut self, cmd: Cmd, from_key: bool, ctx: &egui::Context) {
        match cmd {
            Cmd::OpenFile => self.open_file_dialog(ctx),
            Cmd::OpenFolder => self.open_folder_dialog(ctx),
            Cmd::Save => self.save(false),
            Cmd::SaveAs => self.save(true),
            Cmd::CloseTab => self.close_active(),
            Cmd::NextTab => self.rotate_tab(1),
            Cmd::PrevTab => self.rotate_tab(-1),
            Cmd::RefreshTree => self.files.refresh(),
            Cmd::ToggleFilePanel => {
                self.cfg.show_files = !self.cfg.show_files;
                self.cfg.save();
            }
            Cmd::ZoomIn => self.set_font(ctx, self.cfg.font_size + 1.0),
            Cmd::ZoomOut => self.set_font(ctx, self.cfg.font_size - 1.0),
            Cmd::ZoomReset => self.set_font(ctx, 13.0),
            Cmd::Undo | Cmd::Redo | Cmd::Cut | Cmd::Copy | Cmd::Paste | Cmd::SelectAll => {
                if !from_key {
                    self.inject_edit_key(ctx, cmd);
                }
            }
            Cmd::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::ToggleTerminal => {
                self.cfg.show_terminal = !self.cfg.show_terminal;
                self.cfg.save();
            }
            Cmd::FocusTerminal => {
                self.cfg.show_terminal = true;
                self.term.focus();
            }
            Cmd::ClearTerminal => self.term.clear(),
            Cmd::RestartTerminal => self.term.restart(self.files.root(), ctx),
            Cmd::Palette => self.palette.toggle(),
            Cmd::Keybinds => self.keybinds_open = !self.keybinds_open,
            Cmd::ResetKeybinds => {
                self.binds = config::merge_binds(Vec::new());
                self.cfg.binds = self.binds.clone();
                self.cfg.save();
            }
        }
    }

    fn open_file_dialog(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new();
        if let Some(root) = self.files.root() {
            dialog = dialog.set_directory(root);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_doc(ctx, path);
        }
    }

    fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.set_root(path);
            self.term.restart(self.files.root(), ctx);
        }
    }

    fn set_root(&mut self, path: PathBuf) {
        self.files.set_root(path.clone());
        self.cfg.last_root = Some(path);
        self.cfg.save();
    }

    fn open_doc(&mut self, ctx: &egui::Context, path: PathBuf) {
        if let Some(index) = self.docs.iter().position(|doc| doc.path == path) {
            self.active = index;
            return;
        }
        match Doc::open(ctx, &path) {
            Ok(doc) => {
                self.docs.push(doc);
                self.active = self.docs.len() - 1;
            }
            Err(error) => eprintln!("Pencil: cannot open {}: {error}", path.display()),
        }
    }

    fn save(&mut self, save_as: bool) {
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        if !doc.is_editable() {
            return;
        }

        let mut target = doc.path.clone();
        if save_as {
            let Some(chosen) = rfd::FileDialog::new().set_file_name(&doc.name).save_file() else {
                return;
            };
            target = chosen;
        }

        if let Err(error) = doc.write_to(&target) {
            eprintln!("Pencil: cannot save {}: {error}", target.display());
            return;
        }
        doc.dirty = false;
        if target != doc.path {
            doc.name = target
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            doc.path = target;
            doc.cache = None;
        }
    }

    fn set_font(&mut self, ctx: &egui::Context, size: f32) {
        self.hl.set_font_size(ctx, size);
        self.cfg.font_size = self.hl.font_size;
        for doc in &mut self.docs {
            doc.cache = None;
        }
        self.cfg.save();
    }

    fn inject_edit_key(&self, ctx: &egui::Context, cmd: Cmd) {
        let key = match cmd {
            Cmd::Undo => Key::Z,
            Cmd::Redo => Key::Y,
            Cmd::Cut => Key::X,
            Cmd::Copy => Key::C,
            Cmd::Paste => Key::V,
            Cmd::SelectAll => Key::A,
            _ => return,
        };
        let modifiers = egui::Modifiers::COMMAND;
        ctx.input_mut(|input| {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            });
        });
    }

    fn close_active(&mut self) {
        if self.active < self.docs.len() {
            self.docs.remove(self.active);
        }
        if self.active >= self.docs.len() {
            self.active = self.docs.len().saturating_sub(1);
        }
    }

    fn rotate_tab(&mut self, step: i32) {
        let count = self.docs.len() as i32;
        if count == 0 {
            return;
        }
        self.active = (self.active as i32 + step).rem_euclid(count) as usize;
    }

    fn show_tabs(&mut self, ui: &mut egui::Ui) {
        if self.docs.is_empty() {
            return;
        }
        let mut activate = None;
        let mut close = None;

        egui::Panel::top("tabs").exact_size(32.0).show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("tab_scroll")
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        for (index, doc) in self.docs.iter().enumerate() {
                            let title = if doc.dirty {
                                format!("{} (unsaved)", doc.name)
                            } else {
                                doc.name.clone()
                            };
                            if ui.selectable_label(index == self.active, title).clicked() {
                                activate = Some(index);
                            }
                            if close_icon(ui).clicked() {
                                close = Some(index);
                            }
                        }
                    });
                });
        });

        if let Some(index) = close {
            self.active = index;
            self.pending.push((Cmd::CloseTab, false));
        } else if let Some(index) = activate {
            self.active = index;
        }
    }

    fn show_files(&mut self, ui: &mut egui::Ui) {
        let selection = self.docs.get(self.active).map(|doc| doc.path.clone());
        let mut open_folder = false;
        let mut refresh = false;
        let mut picked = None;

        let panel = egui::Panel::left("files")
            .resizable(true)
            .default_size(self.cfg.file_width)
            .min_size(120.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(root) = self.files.root() {
                        let name = root
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| root.display().to_string());
                        ui.label(egui::RichText::new(name).strong());
                        if ui.small_button("Refresh").clicked() {
                            refresh = true;
                        }
                    } else if ui.button("Open folder").clicked() {
                        open_folder = true;
                    }
                });
                picked = self.files.show(ui, selection.as_deref());
            });
        self.files_rect = panel.response.rect;

        if refresh {
            self.pending.push((Cmd::RefreshTree, false));
        }
        if open_folder {
            self.pending.push((Cmd::OpenFolder, false));
        }
        if let Some(path) = picked {
            self.open_doc(ui.ctx(), path);
        }
    }

    fn show_terminal(&mut self, ui: &mut egui::Ui) {
        if !self.cfg.show_terminal {
            return;
        }
        let font_size = self.hl.font_size;
        let mut commands = Vec::new();
        let panel = egui::Panel::bottom("terminal")
            .resizable(true)
            .default_size(self.cfg.terminal_height)
            .min_size(60.0)
            .show(ui, |ui| {
                commands = self.term.show(ui, font_size);
            });
        self.terminal_rect = panel.response.rect;
        for cmd in commands {
            self.pending.push((cmd, false));
        }
    }

    /// Save the panel sizes the user dragged to, so the next run starts with
    /// them. It runs when the mouse is let go, so a drag writes the file once.
    fn save_panel_sizes(&mut self, ctx: &egui::Context) {
        if !ctx.input(|input| input.pointer.any_released()) {
            return;
        }
        let mut changed = false;
        if self.cfg.show_files {
            changed = self.cfg.set_file_width(self.files_rect.width());
        }
        if self.cfg.show_terminal {
            changed |= self.cfg.set_terminal_height(self.terminal_rect.height());
        }
        // A test must never write the user's settings file.
        if changed && !cfg!(test) {
            self.cfg.save();
        }
    }

    /// Put the app in the state asked for by `PENCIL_CAPTURE_SCREEN`.
    fn apply_capture_screen(&mut self) {
        let Some(capture) = &self.capture else {
            return;
        };
        if capture.frame() != 1 {
            return;
        }
        let screen = capture.screen;

        if let Some(doc) = self.docs.get_mut(self.active) {
            if doc.is_editable() {
                doc.dirty = true;
            }
        }
        match screen {
            crate::capture::Screen::Editor => {}
            crate::capture::Screen::Palette => self.palette.toggle(),
            crate::capture::Screen::Keybinds => self.keybinds_open = true,
        }
    }

    fn show_overlays(&mut self, ctx: &egui::Context) {
        if let Some(cmd) = self.palette.show(ctx) {
            self.pending.push((cmd, false));
        }
        if keybinds::window(
            ctx,
            &mut self.keybinds_open,
            &mut self.binds,
            &mut self.recording,
        ) {
            self.cfg.binds = self.binds.clone();
            self.cfg.save();
        }
    }

    fn show_editor(&mut self, ui: &mut egui::Ui) {
        let active = self.active;
        let hl = &self.hl;
        let frame = egui::Frame::NONE
            .fill(hl.background())
            .inner_margin(egui::Margin::same(6));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if let Some(doc) = self.docs.get_mut(active) {
                editor::show(ui, doc, hl);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.weak("Ctrl+O");
                });
            }
        });
    }
}

impl eframe::App for Pencil {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame_ui(ui);
    }
}

impl Pencil {
    /// One frame of the whole editor. `App::ui` calls it, and the layout test
    /// drives it directly, so the test runs the same panel code as the app.
    pub fn frame_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(capture) = &mut self.capture {
            capture.begin_frame(&ctx);
        }
        self.apply_capture_screen();
        self.handle_keys(&ctx);
        self.show_tabs(ui);
        self.show_terminal(ui);
        if self.cfg.show_files {
            self.show_files(ui);
        }
        self.show_editor(ui);
        self.save_panel_sizes(&ctx);
        if let Some(log) = &mut self.rect_log {
            log.note(&ctx, self.terminal_rect);
        }
        self.show_overlays(&ctx);
        self.run_pending(&ctx);
    }
}

/// A small cross drawn with two lines. It is a shape, not a character.
fn close_icon(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let color = if response.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        let stroke = egui::Stroke::new(1.5, color);
        let inner = rect.shrink(4.0);
        ui.painter()
            .line_segment([inner.left_top(), inner.right_bottom()], stroke);
        ui.painter()
            .line_segment([inner.right_top(), inner.left_bottom()], stroke);
    }
    response
}

fn pressed_keys(ctx: &egui::Context) -> Vec<(Key, egui::Modifiers)> {
    ctx.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
            .collect()
    })
}

fn shortcut_of(key: Key, modifiers: egui::Modifiers) -> Shortcut {
    Shortcut {
        key,
        ctrl: modifiers.command,
        shift: modifiers.shift,
        alt: modifiers.alt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [f32; 2] = [1200.0, 760.0];

    /// The real app, built from a plain egui context. Its shell and its panels
    /// are the ones the window uses.
    fn app() -> (egui::Context, Pencil) {
        let ctx = egui::Context::default();
        let mut app = Pencil::build(&ctx, Some(PathBuf::from("src/app.rs")));
        app.cfg.show_terminal = true;
        app.cfg.show_files = true;
        (ctx, app)
    }

    /// Draw one frame of the real app and return the panel rects.
    fn frame(
        ctx: &egui::Context,
        app: &mut Pencil,
        events: Vec<egui::Event>,
    ) -> (egui::Rect, egui::Rect) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(SCREEN[0], SCREEN[1]),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| app.frame_ui(ui));
        out.textures_delta.clear();
        (app.terminal_rect, app.files_rect)
    }

    fn same_edge(heights: &[f32]) -> bool {
        heights
            .iter()
            .all(|height| (height - heights[0]).abs() < 0.01)
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// Press on a panel edge, drag it by `dx`/`dy`, then let go.
    fn drag(ctx: &egui::Context, app: &mut Pencil, at: egui::Pos2, dx: f32, dy: f32) {
        frame(ctx, app, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, app, vec![button(at, true)]);
        for step in 1..=8 {
            let part = step as f32 / 8.0;
            frame(
                ctx,
                app,
                vec![egui::Event::PointerMoved(egui::pos2(
                    at.x + dx * part,
                    at.y + dy * part,
                ))],
            );
        }
        frame(
            ctx,
            app,
            vec![button(egui::pos2(at.x + dx, at.y + dy), false)],
        );
    }

    /// Move the pointer over the whole window for 130 frames. The terminal must
    /// keep its top edge and its height, and the file panel its width.
    #[test]
    fn moving_the_pointer_does_not_resize_the_terminal() {
        let (ctx, mut app) = app();
        let mut heights = Vec::new();
        let mut tops = Vec::new();
        let mut widths = Vec::new();

        for index in 0..130 {
            let x = 20.0 + (index as f32 * 137.0) % (SCREEN[0] - 40.0);
            let y = 20.0 + (index as f32 * 211.0) % (SCREEN[1] - 40.0);
            let (terminal, files) = frame(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(egui::pos2(x, y))],
            );
            heights.push(terminal.height());
            tops.push(terminal.top());
            widths.push(files.width());
        }

        println!("terminal heights: {heights:?}");
        println!("terminal tops: {tops:?}");
        println!("file panel widths: {widths:?}");

        assert!(same_edge(&heights), "terminal height changed: {heights:?}");
        assert!(same_edge(&tops), "terminal top edge moved: {tops:?}");
        assert!(same_edge(&widths), "file panel width changed: {widths:?}");
    }

    /// A real drag on the panel edge must resize it, and the new size must hold.
    #[test]
    fn dragging_the_terminal_edge_resizes_and_holds() {
        let (ctx, mut app) = app();
        let (start, _) = frame(&ctx, &mut app, vec![]);
        let handle = egui::pos2(600.0, start.top());

        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(handle)]);
        frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerButton {
                pos: handle,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            }],
        );
        for step in 1..=8 {
            let y = handle.y - step as f32 * 10.0;
            frame(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(egui::pos2(handle.x, y))],
            );
        }
        let end = egui::pos2(handle.x, handle.y - 80.0);
        let (dragged, __) = frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        );

        let mut heights = Vec::new();
        for _ in 0..20 {
            let (terminal, _) = frame(&ctx, &mut app, vec![]);
            heights.push(terminal.height());
        }

        println!(
            "terminal height {} before the drag, {} after, then {heights:?}",
            start.height(),
            dragged.height()
        );

        assert!(
            dragged.height() > start.height() + 30.0,
            "the drag did not resize the panel: {} then {}",
            start.height(),
            dragged.height()
        );
        assert!(same_edge(&heights), "the new size did not hold: {heights:?}");
        assert!((heights[0] - dragged.height()).abs() < 0.01);
    }

    /// A burst of output must scroll inside the panel, not push it up.
    #[test]
    fn long_output_scrolls_inside_the_terminal() {
        let (ctx, mut app) = app();
        let (start, _) = frame(&ctx, &mut app, vec![]);

        let mut burst = String::new();
        for index in 0..3000 {
            burst.push_str(&format!("line {index} of terminal output\n"));
        }
        app.term.push_output(&burst);

        let mut heights = Vec::new();
        for _ in 0..30 {
            let (terminal, _) = frame(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(egui::pos2(600.0, 740.0))],
            );
            heights.push(terminal.height());
        }

        println!(
            "terminal height {} before {:.0} kB of output, then {heights:?}",
            start.height(),
            burst.len() as f32 / 1000.0
        );

        assert!(same_edge(&heights), "output changed the panel height: {heights:?}");
        assert!((heights[0] - start.height()).abs() < 0.01);
    }

    /// A size the user drags to must come back after a restart. A new egui
    /// context has no panel memory, the same as a new run of the app.
    #[test]
    fn panel_sizes_survive_a_restart() {
        let (ctx, mut app) = app();
        let (terminal, files) = frame(&ctx, &mut app, vec![]);

        drag(&ctx, &mut app, egui::pos2(600.0, terminal.top()), 0.0, -80.0);
        drag(&ctx, &mut app, egui::pos2(files.right(), 400.0), 60.0, 0.0);

        let saved_height = app.cfg.terminal_height;
        let saved_width = app.cfg.file_width;

        let ctx = egui::Context::default();
        let mut restarted = Pencil::build_cfg(
            &ctx,
            Some(PathBuf::from("src/app.rs")),
            app.cfg.clone(),
        );
        let (terminal, files) = frame(&ctx, &mut restarted, vec![]);

        println!(
            "saved terminal {} and file panel {}, restart gave {} and {}",
            saved_height,
            saved_width,
            terminal.height(),
            files.width()
        );

        assert!(
            saved_height > 250.0,
            "the drag did not save a taller terminal: {saved_height}"
        );
        assert!(
            saved_width > 230.0,
            "the drag did not save a wider file panel: {saved_width}"
        );
        assert!(
            (terminal.height() - saved_height).abs() < 1.0,
            "the terminal came back at {} instead of {saved_height}",
            terminal.height()
        );
        assert!(
            (files.width() - saved_width).abs() < 1.0,
            "the file panel came back at {} instead of {saved_width}",
            files.width()
        );
    }
}
