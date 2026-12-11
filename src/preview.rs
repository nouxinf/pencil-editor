//! Picture preview for image files.

use std::path::Path;

use eframe::egui::{self, load::SizedTexture, ColorImage, TextureHandle, TextureOptions, Vec2};

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "ico", "tif", "tiff", "tga", "dds", "exr", "hdr",
    "pnm", "pbm", "pgm", "ppm", "ff", "qoi",
];

pub struct Preview {
    texture: Option<TextureHandle>,
    error: Option<String>,
    pixels: Vec2,
}

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
        .unwrap_or(false)
}

pub fn load(ctx: &egui::Context, path: &Path) -> Preview {
    match image::open(path) {
        Ok(picture) => {
            let rgba = picture.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let name = format!("preview:{}", path.display());
            let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
            Preview {
                texture: Some(texture),
                error: None,
                pixels: Vec2::new(size[0] as f32, size[1] as f32),
            }
        }
        Err(error) => Preview {
            texture: None,
            error: Some(error.to_string()),
            pixels: Vec2::ZERO,
        },
    }
}

pub fn show(ui: &mut egui::Ui, preview: &Preview) {
    if let Some(error) = &preview.error {
        ui.centered_and_justified(|ui| {
            ui.weak(error);
        });
        return;
    }

    let Some(texture) = &preview.texture else {
        return;
    };
    if preview.pixels.x <= 0.0 || preview.pixels.y <= 0.0 {
        return;
    }

    let available = ui.available_size();
    let fit = (available.x / preview.pixels.x)
        .min(available.y / preview.pixels.y)
        .min(1.0);
    let size = preview.pixels * fit.max(0.02);

    ui.centered_and_justified(|ui| {
        ui.add(egui::Image::new(SizedTexture::new(texture.id(), size)));
    });
}
