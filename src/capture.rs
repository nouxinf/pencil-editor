//! Dev-only capture of rendered frames.
//!
//! This runs only when `PENCIL_CAPTURE` names a PNG file, so a normal run and
//! the shipped UI never touch it. `PENCIL_CAPTURE_SCREEN` picks the state to
//! capture: `editor` (default), `palette` or `keybinds`.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use eframe::egui;

/// Frame to capture. Later frames have settled layout and fonts.
const CAPTURE_FRAME: u32 = 8;

#[derive(Clone, Copy)]
pub enum Screen {
    Editor,
    Palette,
    Keybinds,
}

/// Layout log for the frame check. Runs only when `PENCIL_RECT_LOG` names a
/// file. The real window then draws `PENCIL_RECT_FRAMES` frames (150 by
/// default) and writes the terminal panel rect of each frame to that file.
pub struct RectLog {
    path: PathBuf,
    target: u32,
    frames: u32,
    rows: Vec<String>,
    done: bool,
}

impl RectLog {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var_os("PENCIL_RECT_LOG").map(PathBuf::from)?;
        let target = std::env::var("PENCIL_RECT_FRAMES")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(150);
        Some(Self {
            path,
            target,
            frames: 0,
            rows: Vec::new(),
            done: false,
        })
    }

    /// Record one frame and close the window on the last frame.
    pub fn note(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        if self.done {
            return;
        }
        self.frames += 1;
        self.rows.push(format!(
            "{} {:.2} {:.2} {:.2} {:.2}",
            self.frames,
            rect.left(),
            rect.top(),
            rect.width(),
            rect.height()
        ));
        // Keep frames coming, so a creeping layout would show up.
        ctx.request_repaint();
        if self.frames >= self.target {
            let text = self.rows.join("\n");
            match std::fs::write(&self.path, text) {
                Ok(()) => println!(
                    "Pencil: wrote {} frames to {}",
                    self.frames,
                    self.path.display()
                ),
                Err(error) => eprintln!(
                    "Pencil: cannot write {}: {error}",
                    self.path.display()
                ),
            }
            self.done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub struct Capture {
    path: PathBuf,
    pub screen: Screen,
    frames: u32,
    written: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    done: bool,
}

impl Capture {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var_os("PENCIL_CAPTURE").map(PathBuf::from)?;
        let screen = match std::env::var("PENCIL_CAPTURE_SCREEN").as_deref() {
            Ok("palette") => Screen::Palette,
            Ok("keybinds") => Screen::Keybinds,
            _ => Screen::Editor,
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Some(Self {
            path,
            screen,
            frames: 0,
            written: Arc::new(AtomicBool::new(false)),
            failed: Arc::new(AtomicBool::new(false)),
            done: false,
        })
    }

    pub fn frame(&self) -> u32 {
        self.frames
    }

    /// Call once at the start of every frame.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        if self.done {
            return;
        }
        self.frames += 1;

        if self.written.load(Ordering::SeqCst) || self.failed.load(Ordering::SeqCst) {
            self.done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if self.frames == CAPTURE_FRAME {
            let path = self.path.clone();
            let written = self.written.clone();
            let failed = self.failed.clone();
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                if write_png(&path, &image).is_ok() {
                    println!("Pencil capture: wrote {}", path.display());
                    written.store(true, Ordering::SeqCst);
                } else {
                    eprintln!("Pencil capture: could not write {}", path.display());
                    failed.store(true, Ordering::SeqCst);
                }
                repaint.request_repaint();
            });
        }

        // Keep frames coming so the screenshot lands and the window can close.
        ctx.request_repaint();
    }
}

fn write_png(path: &Path, image: &egui::ColorImage) -> Result<(), image::ImageError> {
    let [width, height] = image.resolution();
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in image.pixels() {
        rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
    }
    image::save_buffer(
        path,
        &rgba,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )
}
