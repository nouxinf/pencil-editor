//! Syntax highlighting through Sublime Text grammars (syntect).

use std::path::Path;

use eframe::egui::{
    self,
    text::{LayoutJob, TextFormat},
    Color32, FontId,
};
use syntect::easy::HighlightLines;
use syntect::highlighting::{Color, Style, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Larger files skip highlighting to keep typing instant.
pub const MAX_HIGHLIGHT_BYTES: usize = 1_500_000;

pub struct Highlighter {
    syntaxes: SyntaxSet,
    theme: Theme,
    pub font_size: f32,
    row_height: f32,
    foreground: Color32,
    background: Color32,
}

impl Highlighter {
    pub fn new(ctx: &egui::Context, font_size: f32) -> Self {
        let mut builder = SyntaxSet::load_defaults_newlines().into_builder();
        if let Some(dir) = crate::config::syntax_dir() {
            if dir.is_dir() {
                let _ = builder.add_from_folder(dir, true);
            }
        }
        let syntaxes = builder.build();

        let mut themes = ThemeSet::load_defaults();
        let theme = themes
            .themes
            .remove("base16-ocean.dark")
            .or_else(|| {
                let first = themes.themes.keys().next().cloned()?;
                themes.themes.remove(&first)
            })
            .unwrap_or_default();

        let foreground = theme.settings.foreground.map_or(Color32::from_gray(220), to_color);
        let background = theme.settings.background.map_or(Color32::from_gray(30), to_color);

        let mut highlighter = Self {
            syntaxes,
            theme,
            font_size,
            row_height: 16.0,
            foreground,
            background,
        };
        highlighter.measure(ctx);
        highlighter
    }

    pub fn set_font_size(&mut self, ctx: &egui::Context, size: f32) {
        self.font_size = size.clamp(8.0, 32.0);
        self.measure(ctx);
    }

    fn measure(&mut self, ctx: &egui::Context) {
        let font_id = self.font_id();
        self.row_height = ctx.fonts_mut(|fonts| fonts.row_height(&font_id));
    }

    pub fn font_id(&self) -> FontId {
        FontId::monospace(self.font_size)
    }

    pub fn row_height(&self) -> f32 {
        self.row_height
    }

    pub fn background(&self) -> Color32 {
        self.background
    }

    /// The grammar for this file: by name, by extension, then by first line.
    pub fn syntax_for(&self, path: &Path, text: &str) -> &SyntaxReference {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
        if let Some(syntax) = self.syntaxes.find_syntax_by_token(name) {
            return syntax;
        }
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            if let Some(syntax) = self.syntaxes.find_syntax_by_extension(extension) {
                return syntax;
            }
        }
        if let Some(first) = text.lines().next() {
            if let Some(syntax) = self.syntaxes.find_syntax_by_first_line(first) {
                return syntax;
            }
        }
        self.syntaxes.find_syntax_plain_text()
    }

    /// Lay out the whole file, one coloured section per token.
    pub fn layout_job(&self, text: &str, path: &Path) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY;
        job.wrap.max_rows = usize::MAX;
        job.break_on_newline = true;

        let font_id = self.font_id();
        let line_height = Some(self.row_height);
        let plain = TextFormat {
            font_id,
            color: self.foreground,
            line_height,
            ..Default::default()
        };

        if text.is_empty() {
            return job;
        }
        if text.len() > MAX_HIGHLIGHT_BYTES {
            job.append(text, 0.0, plain);
            return job;
        }

        let syntax = self.syntax_for(path, text);
        let mut highlighter = HighlightLines::new(syntax, &self.theme);
        for line in LinesWithEndings::from(text) {
            match highlighter.highlight_line(line, &self.syntaxes) {
                Ok(spans) => {
                    for (style, piece) in spans {
                        if piece.is_empty() {
                            continue;
                        }
                        job.append(piece, 0.0, self.format(&style, line_height));
                    }
                }
                Err(_) => job.append(line, 0.0, plain.clone()),
            }
        }

        // The text edit needs a galley with exactly the buffer text.
        if job.text.len() != text.len() {
            job.text.clear();
            job.sections.clear();
            job.append(text, 0.0, plain);
        }
        job
    }

    fn format(&self, style: &Style, line_height: Option<f32>) -> TextFormat {
        TextFormat {
            font_id: self.font_id(),
            color: to_color(style.foreground),
            line_height,
            ..Default::default()
        }
    }
}

fn to_color(color: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}
