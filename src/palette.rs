//! The command bar and the keybind editor.

use eframe::egui::{self, Align2, Key};

use crate::commands::{fuzzy_match, Cmd};

pub struct Palette {
    pub open: bool,
    query: String,
    selected: usize,
    focus: bool,
}

impl Palette {
    pub fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected: 0,
            focus: false,
        }
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.open = false;
            return;
        }
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }

    /// Draw the bar and return the command the user picked.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Cmd> {
        if !self.open {
            return None;
        }

        let mut chosen = None;
        let mut close = false;

        egui::Window::new("command_bar")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_TOP, [0.0, 70.0])
            .min_width(520.0)
            .max_width(520.0)
            .show(ctx, |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(">")
                        .desired_width(f32::INFINITY),
                );
                if self.focus {
                    response.request_focus();
                    self.focus = false;
                }

                let results: Vec<Cmd> = Cmd::ALL
                    .iter()
                    .copied()
                    .filter(|cmd| fuzzy_match(&self.query, cmd.title()))
                    .collect();
                self.selected = self.selected.min(results.len().saturating_sub(1));

                if ui.input(|input| input.key_pressed(Key::ArrowDown)) {
                    self.selected = (self.selected + 1).min(results.len().saturating_sub(1));
                }
                if ui.input(|input| input.key_pressed(Key::ArrowUp)) {
                    self.selected = self.selected.saturating_sub(1);
                }
                if ui.input(|input| input.key_pressed(Key::Escape)) {
                    close = true;
                }

                egui::ScrollArea::vertical()
                    .id_salt("command_results")
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (index, cmd) in results.iter().enumerate() {
                            let selected = index == self.selected;
                            let row = ui.selectable_label(selected, cmd.title());
                            if selected {
                                row.scroll_to_me(None);
                            }
                            if row.clicked() {
                                chosen = Some(*cmd);
                            }
                        }
                    });

                if ui.input(|input| input.key_pressed(Key::Enter)) {
                    chosen = results.get(self.selected).copied();
                }
            });

        if close || chosen.is_some() {
            self.open = false;
        }
        chosen
    }
}
