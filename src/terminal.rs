//! A shell in a bottom panel. Output arrives on a reader thread.

use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex},
};

use eframe::egui::{self, FontId, Key, RichText};

use crate::commands::Cmd;

/// Bytes kept in memory. Older output is dropped.
const MAX_OUTPUT: usize = 200_000;
/// Characters painted each frame.
const TAIL_CHARS: usize = 8_000;

pub struct Terminal {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    output: Arc<Mutex<String>>,
    input: String,
    history: Vec<String>,
    history_index: Option<usize>,
    focus: bool,
}

impl Terminal {
    pub fn new(cwd: Option<&Path>, ctx: &egui::Context) -> Self {
        let mut terminal = Self {
            child: None,
            stdin: None,
            output: Arc::new(Mutex::new(String::new())),
            input: String::new(),
            history: Vec::new(),
            history_index: None,
            focus: false,
        };
        terminal.start(cwd, ctx);
        terminal
    }

    pub fn restart(&mut self, cwd: Option<&Path>, ctx: &egui::Context) {
        self.stop();
        self.start(cwd, ctx);
    }

    pub fn focus(&mut self) {
        self.focus = true;
    }

    /// Add output without a shell, for the layout test.
    #[cfg(test)]
    pub fn push_output(&self, text: &str) {
        if let Ok(mut output) = self.output.lock() {
            output.push_str(text);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut output) = self.output.lock() {
            output.clear();
        }
    }

    fn start(&mut self, cwd: Option<&Path>, ctx: &egui::Context) {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd.exe");
            command.args(["/D", "/Q"]);
            command
        } else {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());
            Command::new(shell)
        };

        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let Ok(mut child) = command.spawn() else {
            return;
        };

        self.stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            read_stream(stdout, self.output.clone(), ctx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            read_stream(stderr, self.output.clone(), ctx.clone());
        }
        self.child = Some(child);
    }

    fn stop(&mut self) {
        self.stdin = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn send(&mut self, line: &str) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        if let Ok(mut output) = self.output.lock() {
            output.push_str("> ");
            output.push_str(line);
            output.push('\n');
        }
        if writeln!(stdin, "{line}").is_err() {
            return;
        }
        let _ = stdin.flush();
        if !line.trim().is_empty() {
            self.history.push(line.to_owned());
        }
        self.history_index = None;
    }

    /// Draw the panel and return the commands the user asked for by clicking.
    pub fn show(&mut self, ui: &mut egui::Ui, font_size: f32) -> Vec<Cmd> {
        let mut commands = Vec::new();

        ui.horizontal(|ui| {
            if ui.small_button("Clear").clicked() {
                commands.push(Cmd::ClearTerminal);
            }
        });

        let tail = {
            let output = self.output.lock().map(|out| out.clone()).unwrap_or_default();
            tail_of(&output, TAIL_CHARS)
        };

        let input_height = 24.0;
        // Leave room for the input row and the gap above it. Without the gap the
        // output is 4 px too tall and the panel grows on every frame.
        let reserved = input_height + ui.spacing().item_spacing.y;
        let height = (ui.available_height() - reserved).max(30.0);
        egui::ScrollArea::vertical()
            .id_salt("terminal_output")
            .stick_to_bottom(true)
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(tail).monospace().size(font_size))
                        .selectable(true),
                );
            });

        let font = FontId::monospace(font_size);
        let response = ui.add_sized(
            [ui.available_width(), input_height],
            egui::TextEdit::singleline(&mut self.input).font(font),
        );

        if self.focus {
            response.request_focus();
            self.focus = false;
        }

        if response.has_focus() {
            if ui.input(|input| input.key_pressed(Key::ArrowUp)) {
                if let Some(index) = self.history_index {
                    self.history_index = Some(index.saturating_sub(1));
                } else if !self.history.is_empty() {
                    self.history_index = Some(self.history.len() - 1);
                }
                if let Some(line) = self.history_index.and_then(|index| self.history.get(index)) {
                    self.input = line.clone();
                }
            }
            if ui.input(|input| input.key_pressed(Key::ArrowDown)) {
                if let Some(index) = self.history_index {
                    if index + 1 < self.history.len() {
                        self.history_index = Some(index + 1);
                        self.input = self.history[index + 1].clone();
                    } else {
                        self.history_index = None;
                        self.input.clear();
                    }
                }
            }
        }

        let submitted = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if submitted {
            let line = std::mem::take(&mut self.input);
            self.send(&line);
            response.request_focus();
        }

        commands
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_stream<R: Read + Send + 'static>(
    mut stream: R,
    output: Arc<Mutex<String>>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    let text = String::from_utf8_lossy(&buffer[..count]).to_string();
                    if let Ok(mut output) = output.lock() {
                        output.push_str(&text);
                        if output.len() > MAX_OUTPUT {
                            let cut = output.len() - MAX_OUTPUT;
                            let cut = (cut..output.len())
                                .find(|index| output.is_char_boundary(*index))
                                .unwrap_or(output.len());
                            output.drain(..cut);
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
    });
}

fn tail_of(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let skip = count - max_chars;
    let byte_start = text
        .char_indices()
        .nth(skip)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    text[byte_start..].to_owned()
}
