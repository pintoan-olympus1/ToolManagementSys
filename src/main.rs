#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod db;
mod excel_io;
mod image_store;
mod label_printer;
mod models;
mod qr;
mod ui;
mod updater;

use std::path::PathBuf;

use anyhow::{Context, Result};
use eframe::egui;

use crate::app::JigsToolsApp;
use crate::db::Database;
use crate::image_store::ImageStore;

fn resolve_app_data_dir() -> Result<PathBuf> {
    let exe_path = std::env::current_exe().context("Cannot resolve executable path")?;
    let exe_dir = exe_path
        .parent()
        .context("Executable has no parent directory")?;

    let is_cargo_target_dir = exe_dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n == "debug" || n == "release")
        .unwrap_or(false);

    let base_dir = if is_cargo_target_dir {
        std::env::current_dir().context("Cannot resolve current working directory")?
    } else {
        exe_dir.to_path_buf()
    };

    Ok(base_dir.join("app_data"))
}

fn main() -> Result<()> {
    let app_data_dir = resolve_app_data_dir()?;
    updater::cleanup_old_executable(&app_data_dir);
    let db_path = app_data_dir.join("jigs_and_tools.db");
    let images_dir = app_data_dir.join("images");

    let db = Database::open(&db_path)?;
    let custom_images_dir = db
        .get_setting("images_dir_path")
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let images = if let Some(custom) = custom_images_dir {
        ImageStore::new(PathBuf::from(custom))
            .or_else(|_| ImageStore::new(images_dir))?
    } else {
        ImageStore::new(images_dir)?
    };

    let window_title = format!("Jigs & Tools Management System v{}", updater::CURRENT_VERSION);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(window_title.clone())
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([1100.0, 700.0]),
        ..Default::default()
    };

    eframe::run_native(
        &window_title,
        native_options,
        Box::new(move |cc| Ok(Box::new(JigsToolsApp::new(cc, db, images, app_data_dir)))),
    )
    .map_err(|e| anyhow::anyhow!("Failed to start GUI: {}", e))?;

    Ok(())
}
