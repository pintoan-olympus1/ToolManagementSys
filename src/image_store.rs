use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use eframe::egui;
use image::imageops::FilterType;
use uuid::Uuid;

pub struct ImageStore {
    images_dir: PathBuf,
    cache: HashMap<String, Option<egui::TextureHandle>>,
}

impl ImageStore {
    pub fn new(images_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&images_dir)
            .with_context(|| format!("Failed to create images directory {:?}", images_dir))?;
        Ok(Self {
            images_dir,
            cache: HashMap::new(),
        })
    }

    /// Opens a native Windows file picker, resizes the chosen image to max 800x800,
    /// saves it as a PNG inside `app_data/images/`, and returns the stored filename.
    pub fn pick_and_import_image(&mut self) -> Result<Option<String>> {
        let Some(picked) = rfd::FileDialog::new()
            .set_title("Select Tool / Jig Photo")
            .add_filter("Image Files", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        else {
            return Ok(None);
        };

        let img = image::open(&picked)
            .with_context(|| format!("Failed to open image file {:?}", picked))?;

        let resized = if img.width() > 800 || img.height() > 800 {
            img.resize(800, 800, FilterType::Lanczos3)
        } else {
            img
        };

        let filename = format!("{}.png", Uuid::new_v4());
        let dest = self.images_dir.join(&filename);
        resized
            .save_with_format(&dest, image::ImageFormat::Png)
            .with_context(|| format!("Failed to save resized image to {:?}", dest))?;

        // Invalidate cache entry if ever reused
        self.cache.remove(&filename);
        Ok(Some(filename))
    }

    /// Loads or retrieves a cached `egui::TextureHandle` for the given stored image filename.
    pub fn get_texture(&mut self, ctx: &egui::Context, filename: &str) -> Option<egui::TextureHandle> {
        if filename.trim().is_empty() {
            return None;
        }
        if let Some(cached) = self.cache.get(filename) {
            return cached.clone();
        }

        let path = self.images_dir.join(filename);
        let handle = match image::open(&path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                Some(ctx.load_texture(
                    format!("tool_img_{}", filename),
                    color_image,
                    egui::TextureOptions::LINEAR,
                ))
            }
            Err(_) => None,
        };

        self.cache.insert(filename.to_string(), handle.clone());
        handle
    }

    /// Renders a square thumbnail or placeholder box at the requested logical size.
    pub fn show_thumbnail(&mut self, ui: &mut egui::Ui, image_path: Option<&str>, size: f32) {
        let desired = egui::vec2(size, size);
        if let Some(filename) = image_path {
            if let Some(tex) = self.get_texture(ui.ctx(), filename) {
                let tex_size = tex.size_vec2();
                let scale = (size / tex_size.x).min(size / tex_size.y);
                let draw_size = tex_size * scale;
                ui.allocate_ui_with_layout(
                    desired,
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        ui.add(
                            egui::Image::new((tex.id(), draw_size))
                                .corner_radius(4.0),
                        );
                    },
                );
                return;
            }
        }

        let p = crate::ui::palette(ui);
        let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
        ui.painter().rect(
            rect,
            4.0,
            p.bg_subcard,
            egui::Stroke::new(1.0_f32, p.border_strong),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No Img",
            egui::FontId::new((size * 0.25).clamp(11.5, 15.0), crate::ui::bold_family()),
            p.text_secondary,
        );
    }
}
