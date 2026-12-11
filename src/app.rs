use std::path::PathBuf;

use eframe::egui::{self, Key, Vec2};

use crate::{
    capture::Capture,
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
}

impl Pencil {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let cfg = Config::load();
        let binds = cfg.binds.clone();
        let hl = Highlighter::new(&cc.egui_ctx, cfg.font_size);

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

        let term = Terminal::new(files.root(), &cc.egui_ctx);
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
        };
        if let Some(path) = start_file {
            app.open_doc(&cc.egui_ctx, path);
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

        egui::Panel::left("files")
            .resizable(true)
            .default_size(190.0)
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
        egui::Panel::bottom("terminal")
            .resizable(true)
            .default_size(190.0)
            .min_size(60.0)
            .show(ui, |ui| {
                commands = self.term.show(ui, font_size);
            });
        for cmd in commands {
            self.pending.push((cmd, false));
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

    /// The bottom panel must keep its height when frames keep coming. It used
    /// to grow by 4 px on every frame, because the terminal output was 4 px
    /// taller than the panel.
    #[test]
    fn terminal_panel_keeps_its_height() {
        let ctx = egui::Context::default();
        let mut term = Terminal::new(None, &ctx);
        let mut heights = Vec::new();

        for _ in 0..10 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                ..Default::default()
            };
            raw.events
                .push(egui::Event::PointerMoved(egui::pos2(500.0, 600.0)));

            let mut height = 0.0;
            let mut out = ctx.run_ui(raw, |ui| {
                height = egui::Panel::bottom("terminal")
                    .resizable(true)
                    .default_size(190.0)
                    .min_size(60.0)
                    .show(ui, |ui| {
                        let _ = term.show(ui, 13.0);
                    })
                    .response
                    .rect
                    .height();
            });
            out.textures_delta.clear();
            heights.push(height);
        }

        assert_eq!(heights[0], 190.0, "heights: {heights:?}");
        assert!(
            heights.iter().all(|height| *height == heights[0]),
            "the terminal panel changed size: {heights:?}"
        );
    }
}
