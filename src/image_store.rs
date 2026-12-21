use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use eframe::egui::{self, Color32};
use image::imageops::FilterType;
use uuid::Uuid;

const ALLOWED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
const MAX_STORED_DIM: u32 = 1200;

pub struct ImageStore {
    images_dir: PathBuf,
    cache: HashMap<String, Option<egui::TextureHandle>>,
}

impl ImageStore {
    pub fn new(images_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&images_dir)
            .with_context(|| format!("Failed to create images directory {:?}", images_dir))?;
        Ok(Self {
            images_dir,
            cache: HashMap::new(),
        })
    }

    pub fn images_dir(&self) -> &Path {
        &self.images_dir
    }

    pub fn set_images_dir(&mut self, new_dir: PathBuf) -> Result<()> {
        fs::create_dir_all(&new_dir)
            .with_context(|| format!("Failed to create images directory {:?}", new_dir))?;
        self.images_dir = new_dir;
        self.cache.clear();
        Ok(())
    }

    /// Sanitizes a Tool Code (reference) for safe Windows filenames.
    /// Keeps ASCII alphanumerics, `-`, and `_`; replaces spaces and invalid chars with `-`.
    pub fn sanitize_reference_for_filename(code: &str) -> String {
        let mut out = String::new();
        let mut last_dash = false;
        for ch in code.trim().chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                out.push(ch);
                last_dash = false;
            } else if ch == '-' {
                if !last_dash && !out.is_empty() {
                    out.push('-');
                    last_dash = true;
                }
            } else if !last_dash && !out.is_empty() {
                out.push('-');
                last_dash = true;
            }
        }
        let trimmed = out.trim_matches('-').to_string();
        if trimmed.is_empty() {
            return "TOOL".to_string();
        }
        let upper = trimmed.to_ascii_uppercase();
        let is_reserved = matches!(
            upper.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        );
        if is_reserved {
            format!("TOOL-{}", trimmed)
        } else {
            trimmed
        }
    }

    /// Checks whether `filename`'s stem matches `<safe_ref>`, `<safe_ref>_...`, or `<safe_ref>-...`.
    pub fn has_reference_prefix(filename: &str, safe_ref: &str) -> bool {
        let stem = Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let pref = safe_ref.to_ascii_lowercase();
        if pref.is_empty() || stem.is_empty() {
            return false;
        }
        stem == pref
            || stem.starts_with(&format!("{}_", pref))
            || stem.starts_with(&format!("{}-", pref))
    }

    fn next_available_reference_filename(&self, safe_ref: &str, reserved: &[String]) -> String {
        for idx in 1..=9999 {
            let candidate = format!("{}_{:02}.png", safe_ref, idx);
            let exists_on_disk = self.images_dir.join(&candidate).exists();
            let exists_in_reserved = reserved.iter().any(|r| r.eq_ignore_ascii_case(&candidate));
            if !exists_on_disk && !exists_in_reserved {
                return candidate;
            }
        }
        format!("{}_{}.png", safe_ref, Uuid::new_v4().simple())
    }

    /// Opens a native multi-file picker, resizes chosen photos up to 1200×1200 PNGs inside
    /// `self.images_dir`, and names them `<TOOL_CODE>_NN.png` when `code_hint` is non-empty
    /// (or `_staging_<uuid>.png` until the user saves a new tool with a code).
    pub fn pick_and_import_images(
        &mut self,
        code_hint: &str,
        existing_in_modal: &[String],
    ) -> Result<Vec<String>> {
        let Some(picked_files) = rfd::FileDialog::new()
            .set_title("Select Tool / Jig Photo(s)")
            .add_filter("Image Files", ALLOWED_EXTENSIONS)
            .pick_files()
        else {
            return Ok(Vec::new());
        };

        let mut reserved: Vec<String> = existing_in_modal.to_vec();
        let mut imported = Vec::new();
        let has_code = !code_hint.trim().is_empty();
        let safe_ref = Self::sanitize_reference_for_filename(code_hint);

        for picked in picked_files {
            let img = image::open(&picked)
                .with_context(|| format!("Failed to open image file {:?}", picked))?;
            let resized = if img.width() > MAX_STORED_DIM || img.height() > MAX_STORED_DIM {
                img.resize(MAX_STORED_DIM, MAX_STORED_DIM, FilterType::Lanczos3)
            } else {
                img
            };

            let filename = if has_code {
                self.next_available_reference_filename(&safe_ref, &reserved)
            } else {
                format!("_staging_{}.png", Uuid::new_v4())
            };

            let dest = self.images_dir.join(&filename);
            resized
                .save_with_format(&dest, image::ImageFormat::Png)
                .with_context(|| format!("Failed to save resized image to {:?}", dest))?;

            self.cache.remove(&filename);
            reserved.push(filename.clone());
            imported.push(filename);
        }

        Ok(imported)
    }

    /// Finalizes tool images on Save:
    /// - Removes files that were previously attached to the tool and dropped during editing.
    /// - Renames staged photos (`_staging_*.png`) or photos from an old Tool Code so every
    ///   attached file starts with `<TOOL_CODE>_NN.png`.
    pub fn finalize_tool_images(
        &mut self,
        tool_code: &str,
        desired_images: &[String],
        previous_saved_images: &[String],
    ) -> Result<Vec<String>> {
        let safe_ref = Self::sanitize_reference_for_filename(tool_code);

        // Delete removed files from disk
        for old_name in previous_saved_images {
            if !desired_images.iter().any(|d| d == old_name) {
                let _ = fs::remove_file(self.images_dir.join(old_name));
                self.cache.remove(old_name);
            }
        }

        let mut final_list: Vec<String> = Vec::with_capacity(desired_images.len());
        for img in desired_images {
            let needs_rename =
                img.starts_with("_staging_") || !Self::has_reference_prefix(img, &safe_ref);
            if needs_rename {
                let new_name = self.next_available_reference_filename(&safe_ref, &final_list);
                let src = self.images_dir.join(img);
                let dst = self.images_dir.join(&new_name);
                if src.exists() {
                    fs::rename(&src, &dst).with_context(|| {
                        format!("Failed to rename image {:?} -> {:?}", src, dst)
                    })?;
                    self.cache.remove(img);
                    self.cache.remove(&new_name);
                    final_list.push(new_name);
                } else {
                    final_list.push(img.clone());
                }
            } else {
                final_list.push(img.clone());
            }
        }

        Ok(final_list)
    }

    pub fn delete_images(&mut self, filenames: &[String]) {
        for f in filenames {
            let _ = fs::remove_file(self.images_dir.join(f));
            self.cache.remove(f);
        }
    }

    pub fn open_folder_in_explorer(&self) -> Result<()> {
        fs::create_dir_all(&self.images_dir)?;
        #[cfg(windows)]
        {
            std::process::Command::new("explorer.exe")
                .arg(&self.images_dir)
                .spawn()
                .with_context(|| format!("Failed to open Explorer at {:?}", self.images_dir))?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            anyhow::bail!("Opening folder in Explorer is only supported on Windows.")
        }
    }

    /// Scans `self.images_dir` for image files whose names match any tool's reference prefix
    /// (`<CODE>.png`, `<CODE>_01.png`, `<CODE>-front.jpg`, etc.) and returns updated lists
    /// only for tools that gained at least one newly discovered image.
    pub fn scan_matching_files_for_tools(
        &self,
        tools: &[(i64, String, Vec<String>)],
    ) -> Result<Vec<(i64, Vec<String>)>> {
        let mut disk_files = Vec::new();
        for entry in fs::read_dir(&self.images_dir)
            .with_context(|| format!("Failed to read images folder {:?}", self.images_dir))?
        {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with("_staging_") {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
                disk_files.push(name.to_string());
            }
        }
        disk_files.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));

        let mut updates = Vec::new();
        for (tool_id, code, current_imgs) in tools {
            let safe_ref = Self::sanitize_reference_for_filename(code);
            let mut combined = current_imgs.clone();
            let mut added = false;
            for fname in &disk_files {
                if Self::has_reference_prefix(fname, &safe_ref)
                    && !combined.iter().any(|c| c.eq_ignore_ascii_case(fname))
                {
                    combined.push(fname.clone());
                    added = true;
                }
            }
            if added {
                updates.push((*tool_id, combined));
            }
        }

        Ok(updates)
    }

    /// Loads or retrieves a cached `egui::TextureHandle` for the given stored image filename.
    pub fn get_texture(
        &mut self,
        ctx: &egui::Context,
        filename: &str,
    ) -> Option<egui::TextureHandle> {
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
                        ui.add(egui::Image::new((tex.id(), draw_size)).corner_radius(4.0));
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

    /// Renders a clickable square thumbnail showing the primary image plus a `+N` badge
    /// when a tool has multiple images. Returns `true` when clicked.
    pub fn show_thumbnail_gallery(
        &mut self,
        ui: &mut egui::Ui,
        images: &[String],
        size: f32,
    ) -> bool {
        let desired = egui::vec2(size, size);
        let sense = if images.is_empty() {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        };
        let (rect, resp) = ui.allocate_exact_size(desired, sense);

        let p = crate::ui::palette(ui);
        let mut drew_image = false;

        if let Some(first) = images.first() {
            if let Some(tex) = self.get_texture(ui.ctx(), first) {
                let tex_size = tex.size_vec2();
                let scale = (size / tex_size.x).min(size / tex_size.y);
                let draw_size = tex_size * scale;
                let img_rect = egui::Rect::from_center_size(rect.center(), draw_size);
                ui.painter().image(
                    tex.id(),
                    img_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                drew_image = true;
            }
        }

        if !drew_image {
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

        if images.len() > 1 {
            let badge_text = format!("+{}", images.len() - 1);
            let font = egui::FontId::new(10.5, crate::ui::bold_family());
            let galley = ui.painter().layout_no_wrap(badge_text, font, Color32::WHITE);
            let pad = egui::vec2(4.0, 1.5);
            let badge_size = galley.size() + pad * 2.0;
            let badge_rect = egui::Rect::from_min_max(
                rect.right_bottom() - badge_size,
                rect.right_bottom(),
            );
            ui.painter().rect_filled(
                badge_rect,
                3.0,
                Color32::from_rgba_unmultiplied(15, 23, 42, 225),
            );
            ui.painter()
                .galley(badge_rect.min + pad, galley, Color32::WHITE);
        }

        if !images.is_empty() {
            if resp.hovered() {
                ui.painter().rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.5_f32, p.accent),
                    egui::StrokeKind::Inside,
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            resp.on_hover_text(format!("Click to view {} image(s)", images.len()))
                .clicked()
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jigs_img_test_{}_{}", tag, Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_sanitize_reference_for_filename() {
        assert_eq!(
            ImageStore::sanitize_reference_for_filename("JIG-ALN-190"),
            "JIG-ALN-190"
        );
        assert_eq!(
            ImageStore::sanitize_reference_for_filename("JIG/190 A:*?\"<>|"),
            "JIG-190-A"
        );
        assert_eq!(ImageStore::sanitize_reference_for_filename("   "), "TOOL");
        assert_eq!(
            ImageStore::sanitize_reference_for_filename("CON"),
            "TOOL-CON"
        );
        assert_eq!(
            ImageStore::sanitize_reference_for_filename("TRQ_01.B"),
            "TRQ_01-B"
        );
    }

    #[test]
    fn test_finalize_tool_images_renames_staged_and_code_change() -> Result<()> {
        let dir = temp_test_dir("finalize");
        let mut store = ImageStore::new(dir.clone())?;

        // Create two staged files + one old saved file to be removed
        let s1 = "_staging_1.png".to_string();
        let s2 = "_staging_2.png".to_string();
        let old_removed = "OLD-01_01.png".to_string();
        fs::write(dir.join(&s1), b"png1")?;
        fs::write(dir.join(&s2), b"png2")?;
        fs::write(dir.join(&old_removed), b"old")?;

        let finalized = store.finalize_tool_images(
            "JIG/190 A",
            &[s1.clone(), s2.clone()],
            &[old_removed.clone()],
        )?;
        assert_eq!(finalized, vec!["JIG-190-A_01.png", "JIG-190-A_02.png"]);
        assert!(!dir.join(&old_removed).exists());
        assert!(dir.join("JIG-190-A_01.png").exists());
        assert!(dir.join("JIG-190-A_02.png").exists());

        // Now simulate renaming Tool Code -> JIG-200
        let renamed = store.finalize_tool_images("JIG-200", &finalized, &finalized)?;
        assert_eq!(renamed, vec!["JIG-200_01.png", "JIG-200_02.png"]);
        assert!(dir.join("JIG-200_01.png").exists());
        assert!(dir.join("JIG-200_02.png").exists());
        assert!(!dir.join("JIG-190-A_01.png").exists());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn test_scan_matching_files_for_tools() -> Result<()> {
        let dir = temp_test_dir("scan");
        let store = ImageStore::new(dir.clone())?;

        fs::write(dir.join("JIG-01_01.png"), b"1")?;
        fs::write(dir.join("JIG-01_02.jpg"), b"2")?;
        fs::write(dir.join("JIG-01-side.webp"), b"3")?;
        fs::write(dir.join("JIG-010_01.png"), b"other")?; // Must NOT match JIG-01!
        fs::write(dir.join("_staging_abc.png"), b"tmp")?;

        let tools = vec![(
            1i64,
            "JIG-01".to_string(),
            vec!["JIG-01_01.png".to_string()],
        )];
        let updates = store.scan_matching_files_for_tools(&tools)?;
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, 1);
        assert_eq!(
            updates[0].1,
            vec!["JIG-01_01.png", "JIG-01-side.webp", "JIG-01_02.jpg"]
        );

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
