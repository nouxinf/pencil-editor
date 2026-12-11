//! Documents and the text view with a line number gutter.

use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, Align2, FontId, Pos2, Sense, Vec2};

use crate::{
    highlight::Highlighter,
    preview::{self, Preview},
};

/// Files up to this size open as editable text.
pub const MAX_EDIT_BYTES: u64 = 2_000_000;
/// Bytes read from a file that is too big to edit.
const HEAD_BYTES: u64 = 64_000;
/// Lines shown for a file that is too big to edit.
const PREVIEW_LINES: usize = 500;

pub enum View {
    Text,
    Image(Preview),
    Binary { size: u64 },
    /// A file that is too big to edit. Only the start is kept.
    Large { head: String, size: u64 },
}

pub struct Doc {
    pub path: PathBuf,
    pub name: String,
    pub text: String,
    pub dirty: bool,
    pub view: View,
    pub cache: Option<(u64, Arc<egui::Galley>)>,
    line_count: usize,
    line_ending: &'static str,
}

impl Doc {
    pub fn open(ctx: &egui::Context, path: &Path) -> std::io::Result<Self> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        let mut doc = Self {
            path: path.to_path_buf(),
            name,
            text: String::new(),
            dirty: false,
            view: View::Text,
            cache: None,
            line_count: 1,
            line_ending: "\n",
        };

        let size = std::fs::metadata(path)?.len();

        if preview::is_image(path) {
            doc.view = View::Image(preview::load(ctx, path));
            return Ok(doc);
        }

        if size > MAX_EDIT_BYTES {
            let head = read_head(path, HEAD_BYTES)?;
            if head.contains(&0) {
                doc.view = View::Binary { size };
            } else {
                let text = String::from_utf8_lossy(&head);
                doc.view = View::Large {
                    head: head_lines(&text, PREVIEW_LINES),
                    size,
                };
            }
            return Ok(doc);
        }

        let bytes = std::fs::read(path)?;
        match String::from_utf8(bytes) {
            Ok(content) if !is_binary(content.as_bytes()) => {
                doc.line_ending = if content.contains("\r\n") { "\r\n" } else { "\n" };
                doc.text = content.replace("\r\n", "\n");
                doc.line_count = count_lines(&doc.text);
            }
            Ok(content) => doc.view = View::Binary {
                size: content.len() as u64,
            },
            Err(error) => doc.view = View::Binary {
                size: error.as_bytes().len() as u64,
            },
        }
        Ok(doc)
    }

    pub fn is_editable(&self) -> bool {
        matches!(self.view, View::Text)
    }

    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        let text = if self.line_ending == "\n" {
            self.text.clone()
        } else {
            self.text.replace('\n', self.line_ending)
        };
        std::fs::write(path, text)
    }
}

fn read_head(path: &Path, bytes: u64) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let mut buffer = Vec::new();
    file.take(bytes).read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn head_lines(text: &str, max_lines: usize) -> String {
    let mut head = String::new();
    for line in text.lines().take(max_lines) {
        head.push_str(line);
        head.push('\n');
    }
    head
}

fn is_binary(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8000)];
    head.contains(&0)
}

fn count_lines(text: &str) -> usize {
    let mut count = text.lines().count();
    if text.ends_with('\n') {
        count += 1;
    }
    count.max(1)
}

fn size_text(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let size = bytes as f64;
    if size >= MB {
        format!("{:.1} MB", size / MB)
    } else if size >= KB {
        format!("{:.0} KB", size / KB)
    } else {
        format!("{bytes} bytes")
    }
}

pub fn show(ui: &mut egui::Ui, doc: &mut Doc, hl: &Highlighter) {
    match &doc.view {
        View::Image(preview) => {
            preview::show(ui, preview);
            return;
        }
        View::Binary { size } => {
            let size = *size;
            ui.centered_and_justified(|ui| {
                ui.weak(format!("Binary file, {}", size_text(size)));
            });
            return;
        }
        View::Large { head, size } => {
            show_large(ui, head, *size, hl);
            return;
        }
        View::Text => {}
    }

    let char_width = ui
        .ctx()
        .fonts_mut(|fonts| fonts.glyph_width(&hl.font_id(), '0'));
    let digits = doc.line_count.max(1).to_string().len();
    let gutter_width = char_width * digits as f32 + 12.0;

    let Doc {
        text,
        path,
        cache,
        dirty,
        line_count,
        ..
    } = doc;
    let path = path.clone();
    let font_id = hl.font_id();
    let row_height = hl.row_height();
    let scroll_id = ui.make_persistent_id(doc_scroll_key(&path));

    let mut changed = false;

    ui.horizontal_top(|ui| {
        let height = ui.available_height();
        let height = if height.is_finite() && height > 0.0 {
            height
        } else {
            320.0
        };
        let (gutter, _) = ui.allocate_exact_size(Vec2::new(gutter_width, height), Sense::hover());

        let mut layouter =
            |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, _wrap_width: f32| -> Arc<egui::Galley> {
                let candidate = buffer.as_str();
                let hash = hash_text(candidate);
                if let Some((cached, galley)) = &*cache {
                    if *cached == hash {
                        return galley.clone();
                    }
                }
                let job = hl.layout_job(candidate, &path);
                let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
                *cache = Some((hash, galley.clone()));
                galley
            };

        let output = egui::ScrollArea::both()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::TextEdit::multiline(text)
                    .font(font_id)
                    .frame(egui::Frame::NONE)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;

        changed = output.response.changed();

        paint_gutter(ui, gutter, &output, row_height, hl.font_size);
    });

    if changed {
        *dirty = true;
        *line_count = count_lines(text);
    }
}

fn show_large(ui: &mut egui::Ui, head: &str, size: u64, hl: &Highlighter) {
    ui.label(
        egui::RichText::new(format!(
            "Large file, {}, read only. Showing the start.",
            size_text(size)
        ))
        .weak(),
    );
    egui::ScrollArea::both()
        .id_salt("large_preview")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(head)
                        .monospace()
                        .size(hl.font_size),
                )
                .selectable(true),
            );
        });
}

fn paint_gutter(
    ui: &egui::Ui,
    gutter: egui::Rect,
    output: &egui::text_edit::TextEditOutput,
    row_height: f32,
    font_size: f32,
) {
    let painter = ui.painter_at(gutter);
    let font = FontId::monospace(font_size * 0.8);
    let color = ui.visuals().weak_text_color();

    let top = output.galley_pos.y;
    let first = ((gutter.top() - top) / row_height).floor().max(0.0) as usize;
    let last = (((gutter.bottom() - top) / row_height).ceil() as usize).min(output.galley.rows.len());

    for index in first..last {
        let Some(row) = output.galley.rows.get(index) else {
            break;
        };
        let y = top + row.pos.y + row_height * 0.5;
        painter.text(
            Pos2::new(gutter.right() - 6.0, y),
            Align2::RIGHT_CENTER,
            (index + 1).to_string(),
            font.clone(),
            color,
        );
    }
}

fn doc_scroll_key(path: &Path) -> String {
    format!("editor_scroll:{}", path.display())
}

pub fn hash_text(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_lines_with_trailing_newline() {
        assert_eq!(count_lines(""), 1);
        assert_eq!(count_lines("a"), 1);
        assert_eq!(count_lines("a\nb"), 2);
        assert_eq!(count_lines("a\nb\n"), 3);
    }

    #[test]
    fn small_file_is_editable() {
        let path = std::env::temp_dir().join("pencil_small_test.txt");
        std::fs::write(&path, "fn main() {\n}\n").unwrap();

        let ctx = egui::Context::default();
        let doc = Doc::open(&ctx, &path).unwrap();
        assert!(doc.is_editable());
        assert!(doc.text.contains("fn main()"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn big_file_opens_read_only() {
        let path = std::env::temp_dir().join("pencil_big_test.txt");
        let mut text = String::new();
        for _ in 0..500_000 {
            text.push_str("a line of text\n");
        }
        std::fs::write(&path, &text).unwrap();

        let ctx = egui::Context::default();
        let doc = Doc::open(&ctx, &path).unwrap();
        assert!(!doc.is_editable());
        assert!(doc.text.is_empty());
        match &doc.view {
            View::Large { head, size } => {
                assert!(*size > MAX_EDIT_BYTES);
                assert!(head.lines().count() <= PREVIEW_LINES);
            }
            _ => panic!("expected a large file view"),
        }
        let _ = std::fs::remove_file(&path);
    }
}
