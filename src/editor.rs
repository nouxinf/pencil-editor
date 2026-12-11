//! Documents and the text view with a line number gutter.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, Align2, FontId, Pos2, Sense, Vec2};

use crate::{
    highlight::Highlighter,
    preview::{self, Preview},
};

pub struct Doc {
    pub path: PathBuf,
    pub name: String,
    pub text: String,
    pub dirty: bool,
    /// Set for files that are not text: the file size in bytes.
    pub binary: Option<u64>,
    /// Set for image files.
    pub preview: Option<Preview>,
    pub cache: Option<(u64, Arc<egui::Galley>)>,
    line_ending: &'static str,
}

impl Doc {
    pub fn open(ctx: &egui::Context, path: &Path) -> std::io::Result<Self> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        if preview::is_image(path) {
            return Ok(Self {
                path: path.to_path_buf(),
                name,
                text: String::new(),
                dirty: false,
                binary: None,
                preview: Some(preview::load(ctx, path)),
                cache: None,
                line_ending: "\n",
            });
        }

        let bytes = std::fs::read(path)?;

        let mut line_ending = "\n";
        let mut text = String::new();
        let mut binary = None;
        match String::from_utf8(bytes) {
            Ok(content) if !is_binary(content.as_bytes()) => {
                line_ending = if content.contains("\r\n") { "\r\n" } else { "\n" };
                text = content.replace("\r\n", "\n");
            }
            Ok(content) => binary = Some(content.len() as u64),
            Err(error) => binary = Some(error.as_bytes().len() as u64),
        }

        Ok(Self {
            path: path.to_path_buf(),
            name,
            text,
            dirty: false,
            binary,
            preview: None,
            cache: None,
            line_ending,
        })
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

fn is_binary(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8000)];
    head.contains(&0)
}

pub fn show(ui: &mut egui::Ui, doc: &mut Doc, hl: &Highlighter) {
    if let Some(preview) = &doc.preview {
        preview::show(ui, preview);
        return;
    }
    if let Some(size) = doc.binary {
        ui.centered_and_justified(|ui| {
            ui.weak(format!("Binary file, {} bytes", size));
        });
        return;
    }

    let char_width = ui
        .ctx()
        .fonts_mut(|fonts| fonts.glyph_width(&hl.font_id(), '0'));
    let digits = doc.text.lines().count().max(1).to_string().len();
    let gutter_width = char_width * digits as f32 + 12.0;

    let Doc {
        text,
        path,
        cache,
        dirty,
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
    }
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
