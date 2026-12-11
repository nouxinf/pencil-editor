//! The keybind editor window.

use eframe::egui::{self, Align, Layout};

use crate::{commands::Cmd, config::Shortcut};

/// Draw the keybind list. Returns `true` when a bind changed.
pub fn window(
    ctx: &egui::Context,
    open: &mut bool,
    binds: &mut [(Cmd, Option<Shortcut>)],
    recording: &mut Option<Cmd>,
) -> bool {
    if !*open {
        return false;
    }

    let mut changed = false;
    let mut close = false;

    egui::Window::new("Keybinds")
        .open(&mut close)
        .resizable(true)
        .default_width(430.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("keybind_list")
                .max_height(480.0)
                .show(ui, |ui| {
                    for (cmd, bind) in binds.iter_mut() {
                        ui.horizontal(|ui| {
                            ui.label(cmd.title());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = if *recording == Some(*cmd) {
                                    "Press keys".to_owned()
                                } else {
                                    match bind {
                                        Some(shortcut) => shortcut.label(),
                                        None => "None".to_owned(),
                                    }
                                };
                                if ui.button(label).clicked() {
                                    *recording = Some(*cmd);
                                }
                                if bind.is_some() && ui.small_button("Remove").clicked() {
                                    *bind = None;
                                    changed = true;
                                }
                            });
                        });
                    }
                });
        });

    if close {
        *open = false;
    }
    changed
}
