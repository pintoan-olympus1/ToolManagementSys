use eframe::egui::{self, Color32, RichText};

use crate::app::JigsToolsApp;
use crate::label_printer::{
    MAX_PTOUCH_LENGTH_MM, MAX_PTOUCH_TAPE_MM, MIN_PTOUCH_LENGTH_MM, MIN_PTOUCH_TAPE_MM,
};
use crate::ui::{self, FontTypeface, FontWeightMode, ThemeMode};
use crate::updater::{self, ReleaseInfo, UpdaterUiState};

fn format_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Settings").color(p.text_primary));
        ui.label(
            RichText::new("Modules, appearance, images folder, and updates")
                .size(14.0)
                .color(p.text_secondary),
        );
    });
    ui.add_space(10.0);

    let mut next_modules = app.enabled_modules;
    let mut modules_changed = false;

    let mut next_ui = app.ui_settings;
    let mut ui_changed = false;

    let updater_state = app.updater_state.clone();
    let mut do_check_update = false;
    let mut do_download_release: Option<ReleaseInfo> = None;
    let mut do_save_token = false;
    let mut do_clear_token = false;
    let mut do_open_images_folder = false;
    let mut do_change_images_folder = false;
    let mut do_reset_images_folder = false;
    let mut do_scan_images_folder = false;
    let current_images_dir = app.images.images_dir().display().to_string();

    egui::ScrollArea::vertical()
        .id_salt("settings_scroll")
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // LEFT COLUMN: Card 1 = Modules | Card 2 = Appearance & Typography
                ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Modules")
                            .size(17.0)
                            .color(p.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Choose which modules are active on this PC.")
                            .size(13.0)
                            .color(p.text_secondary),
                    );
                    ui.add_space(10.0);

                    let tools_can_toggle =
                        next_modules.label_printer || !next_modules.tools_management;
                    ui::subcard_frame(ui, next_modules.tools_management).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let resp = ui.add_enabled(
                                tools_can_toggle,
                                egui::Checkbox::new(
                                    &mut next_modules.tools_management,
                                    ui::strong_text("Tools Management").color(p.text_primary),
                                ),
                            );
                            if resp.changed() {
                                modules_changed = true;
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Catalog, work standards, storage movements, and tool requests",
                            )
                            .size(12.5)
                            .color(p.text_secondary),
                        );
                    });

                    ui.add_space(8.0);

                    let printer_can_toggle =
                        next_modules.tools_management || !next_modules.label_printer;
                    ui::subcard_frame(ui, next_modules.label_printer).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let resp = ui.add_enabled(
                                printer_can_toggle,
                                egui::Checkbox::new(
                                    &mut next_modules.label_printer,
                                    ui::strong_text("Label Printer").color(p.text_primary),
                                ),
                            );
                            if resp.changed() {
                                modules_changed = true;
                            }
                        });
                        ui.label(
                            RichText::new("80x30mm Return Label and Text Only printer")
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                    });

                    if !next_modules.both_enabled() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Single-module mode active (at least one module must remain enabled).",
                            )
                            .size(12.5)
                            .color(p.accent_text),
                        );
                    }
                });

                cols[0].add_space(12.0);

                ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Appearance & Typography")
                            .size(17.0)
                            .color(p.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Changes apply immediately and save automatically.")
                            .size(13.0)
                            .color(p.text_secondary),
                    );
                    ui.add_space(12.0);

                    egui::Grid::new("settings_appearance_grid")
                        .num_columns(2)
                        .spacing([14.0, 12.0])
                        .show(ui, |ui| {
                            // Theme
                            ui.label(
                                ui::strong_text("Theme:")
                                    .size(14.0)
                                    .color(p.text_primary),
                            );
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(next_ui.theme == ThemeMode::Light, "Light")
                                    .clicked()
                                {
                                    next_ui.theme = ThemeMode::Light;
                                    ui_changed = true;
                                }
                                if ui
                                    .selectable_label(next_ui.theme == ThemeMode::Dark, "Dark")
                                    .clicked()
                                {
                                    next_ui.theme = ThemeMode::Dark;
                                    ui_changed = true;
                                }
                            });
                            ui.end_row();

                            // Font Family (dropdown only — no duplicate buttons)
                            ui.label(
                                ui::strong_text("Font:")
                                    .size(14.0)
                                    .color(p.text_primary),
                            );
                            egui::ComboBox::from_id_salt("settings_typeface_combo")
                                .selected_text(next_ui.typeface.label())
                                .width(190.0)
                                .show_ui(ui, |ui| {
                                    for tf in FontTypeface::ALL {
                                        if ui
                                            .selectable_value(
                                                &mut next_ui.typeface,
                                                *tf,
                                                tf.label(),
                                            )
                                            .clicked()
                                        {
                                            ui_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();

                            // Font Weight
                            ui.label(
                                ui::strong_text("Weight:")
                                    .size(14.0)
                                    .color(p.text_primary),
                            );
                            ui.horizontal(|ui| {
                                for w in FontWeightMode::ALL {
                                    if ui
                                        .selectable_label(next_ui.weight == *w, w.label())
                                        .clicked()
                                    {
                                        next_ui.weight = *w;
                                        ui_changed = true;
                                    }
                                }
                            });
                            ui.end_row();

                            // Text Zoom (slider + Reset when non-100%)
                            ui.label(
                                ui::strong_text("Zoom:")
                                    .size(14.0)
                                    .color(p.text_primary),
                            );
                            let mut scale_pct = (next_ui.font_scale * 100.0).round() as i32;
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut scale_pct, 85..=135)
                                            .suffix("%")
                                            .step_by(5.0),
                                    )
                                    .changed()
                                {
                                    next_ui.font_scale =
                                        (scale_pct as f32 / 100.0).clamp(0.85, 1.35);
                                    ui_changed = true;
                                }
                                if scale_pct != 100 && ui::compact_button(ui, "Reset").clicked() {
                                    next_ui.font_scale = 1.0;
                                    ui_changed = true;
                                }
                            });
                            ui.end_row();
                        });
                });

                cols[0].add_space(12.0);

                // Card 3 (Left): Label Printers Setup (Zebra vs Brother P-Touch Cube)
                if !app.printers_loaded {
                    app.refresh_installed_printers();
                }
                let installed = app.installed_printers.clone();
                let mut cur_ret_printer = app.printer_name_return.clone();
                let mut cur_jig_printer = app.printer_name_jig.clone();
                let mut ret_printer_changed = false;
                let mut jig_printer_changed = false;
                let mut jig_dims_changed = false;
                let mut refresh_printers_clicked = false;
                let ptouch_dims = app.jig_label.format_dims();

                ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            ui::strong_text("Label Printers")
                                .size(17.0)
                                .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui::compact_button(ui, "Refresh").clicked() {
                                refresh_printers_clicked = true;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "Assign separate Windows printers for Return/Text labels (80×30mm) and P-Touch Cube Jig/Position labels ({}).",
                            ptouch_dims
                        ))
                        .size(13.0)
                        .color(p.text_secondary),
                    );
                    ui.add_space(8.0);

                    egui::Grid::new("settings_printers_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(
                                ui::strong_text("Return / Text (80×30mm):")
                                    .size(13.5)
                                    .color(p.text_primary),
                            );
                            let ret_label = cur_ret_printer
                                .as_deref()
                                .unwrap_or("System Default / Ask");
                            egui::ComboBox::from_id_salt("settings_printer_return")
                                .selected_text(ret_label)
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut cur_ret_printer,
                                            None,
                                            "System Default / Ask",
                                        )
                                        .clicked()
                                    {
                                        ret_printer_changed = true;
                                    }
                                    for name in &installed {
                                        if ui
                                            .selectable_value(
                                                &mut cur_ret_printer,
                                                Some(name.clone()),
                                                name,
                                            )
                                            .clicked()
                                        {
                                            ret_printer_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();

                            ui.label(
                                ui::strong_text(format!("P-Touch ({} Jig/Pos):", ptouch_dims))
                                    .size(13.5)
                                    .color(p.text_primary),
                            );
                            let jig_label = cur_jig_printer
                                .as_deref()
                                .unwrap_or("System Default / Ask");
                            egui::ComboBox::from_id_salt("settings_printer_jig")
                                .selected_text(jig_label)
                                .width(220.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut cur_jig_printer,
                                            None,
                                            "System Default / Ask",
                                        )
                                        .clicked()
                                    {
                                        jig_printer_changed = true;
                                    }
                                    for name in &installed {
                                        if ui
                                            .selectable_value(
                                                &mut cur_jig_printer,
                                                Some(name.clone()),
                                                name,
                                            )
                                            .clicked()
                                        {
                                            jig_printer_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();

                            ui.label(
                                ui::strong_text("P-Touch Size (Tape × Length):")
                                    .size(13.5)
                                    .color(p.text_primary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut app.jig_label.tape_height_mm)
                                            .range(MIN_PTOUCH_TAPE_MM..=MAX_PTOUCH_TAPE_MM)
                                            .speed(0.5)
                                            .suffix(" mm"),
                                    )
                                    .changed()
                                {
                                    jig_dims_changed = true;
                                }
                                ui.label(RichText::new("×").strong().color(p.text_secondary));
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut app.jig_label.label_length_mm)
                                            .range(MIN_PTOUCH_LENGTH_MM..=MAX_PTOUCH_LENGTH_MM)
                                            .speed(0.5)
                                            .suffix(" mm"),
                                    )
                                    .changed()
                                {
                                    jig_dims_changed = true;
                                }
                                if !app.jig_label.is_default_dims()
                                    && ui::compact_button(ui, "Reset 18×35").clicked()
                                {
                                    app.jig_label.reset_dimensions();
                                    jig_dims_changed = true;
                                }
                            });
                            ui.end_row();
                        });
                });

                if refresh_printers_clicked {
                    app.refresh_installed_printers();
                }
                if ret_printer_changed {
                    app.set_printer_name_return(cur_ret_printer);
                }
                if jig_printer_changed {
                    app.set_printer_name_jig(cur_jig_printer);
                }
                if jig_dims_changed {
                    app.save_jig_label_settings();
                }

                // RIGHT COLUMN: Card 3 = Tool Images Folder | Card 4 = Application Updates
                ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Tool Images Folder")
                            .size(17.0)
                            .color(p.text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(
                            "Multiple photos per tool named with its Tool Code reference (e.g. JIG-ALN-190_01.png).",
                        )
                        .size(13.0)
                        .color(p.text_secondary),
                    );
                    ui.add_space(8.0);
                    ui::subcard_frame(ui, false).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(&current_images_dir)
                                .size(12.5)
                                .color(p.accent_text),
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui::compact_button(ui, "Open Folder").clicked() {
                            do_open_images_folder = true;
                        }
                        if ui::compact_button(ui, "Change...").clicked() {
                            do_change_images_folder = true;
                        }
                        if ui::compact_button(ui, "Reset").clicked() {
                            do_reset_images_folder = true;
                        }
                        if ui::primary_compact_button(ui, "Scan by Reference").clicked() {
                            do_scan_images_folder = true;
                        }
                    });
                });

                cols[1].add_space(12.0);

                ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Application Version & Updates")
                            .size(17.0)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Installed:")
                                .size(13.5)
                                .color(p.text_secondary),
                        );
                        ui::code_badge(ui, &format!("v{}", updater::CURRENT_VERSION));
                        ui.label(
                            RichText::new(format!("•  {}", updater::GITHUB_REPO))
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                    });

                    ui.add_space(10.0);

                    let is_busy = matches!(
                        updater_state,
                        UpdaterUiState::Checking
                            | UpdaterUiState::Downloading { .. }
                            | UpdaterUiState::Installing { .. }
                    );

                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !is_busy,
                                egui::Button::new(
                                    RichText::new("Check for Updates")
                                        .family(ui::bold_family())
                                        .color(Color32::WHITE),
                                )
                                .fill(p.accent),
                            )
                            .clicked()
                        {
                            do_check_update = true;
                        }
                        if ui::compact_button(ui, "GitHub Releases").clicked() {
                            open_external_url(updater::GITHUB_RELEASES_WEB_URL);
                        }
                    });

                    ui.add_space(10.0);

                    match &updater_state {
                        UpdaterUiState::Idle => {
                            ui.label(
                                RichText::new(
                                    "Updates are checked on demand only (no background checks on startup).",
                                )
                                .size(13.0)
                                .color(p.text_secondary),
                            );
                        }
                        UpdaterUiState::Checking => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    ui::strong_text("Checking GitHub Releases...")
                                        .size(13.5)
                                        .color(p.text_primary),
                                );
                            });
                        }
                        UpdaterUiState::UpToDate { checked_at } => {
                            let (bg, fg) = if p.dark_mode {
                                (
                                    Color32::from_rgb(20, 83, 45),
                                    Color32::from_rgb(220, 252, 231),
                                )
                            } else {
                                (
                                    Color32::from_rgb(220, 252, 231),
                                    Color32::from_rgb(22, 101, 52),
                                )
                            };
                            egui::Frame::new()
                                .fill(bg)
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        ui::strong_text(format!(
                                            "Latest version installed (v{})  •  Checked at {}",
                                            updater::CURRENT_VERSION,
                                            checked_at
                                        ))
                                        .size(13.0)
                                        .color(fg),
                                    );
                                });
                        }
                        UpdaterUiState::UpdateAvailable(info) => {
                            ui::subcard_frame(ui, true).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        ui::strong_text(format!(
                                            "New Release Available: {}",
                                            info.tag_name
                                        ))
                                        .size(15.0)
                                        .color(p.accent_text),
                                    );
                                    if info.exe_asset.size > 0 {
                                        ui.label(
                                            RichText::new(format!(
                                                "({})",
                                                format_mb(info.exe_asset.size)
                                            ))
                                            .size(13.0)
                                            .color(p.text_secondary),
                                        );
                                    }
                                });

                                if !info.title.is_empty() && info.title != info.tag_name {
                                    ui.label(
                                        RichText::new(&info.title)
                                            .size(13.5)
                                            .color(p.text_primary),
                                    );
                                }
                                if !info.published_at.is_empty() {
                                    ui.label(
                                        RichText::new(format!("Published: {}", info.published_at))
                                            .size(12.5)
                                            .color(p.text_secondary),
                                    );
                                }

                                if !info.body.trim().is_empty() {
                                    ui.add_space(6.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("update_release_notes")
                                        .max_height(120.0)
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(info.body.trim())
                                                    .size(12.5)
                                                    .color(p.text_primary),
                                            );
                                        });
                                }

                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui::success_compact_button(
                                        ui,
                                        &format!(
                                            "Download & Install ({})",
                                            info.tag_name
                                        ),
                                    )
                                    .clicked()
                                    {
                                        do_download_release = Some(info.clone());
                                    }
                                    if ui::compact_button(ui, "Release Notes").clicked() {
                                        open_external_url(&info.html_url);
                                    }
                                });
                            });
                        }
                        UpdaterUiState::Downloading {
                            release,
                            downloaded_bytes,
                            total_bytes,
                            status_text,
                        } => {
                            let progress = if *total_bytes > 0 {
                                (*downloaded_bytes as f32 / *total_bytes as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let text = if *total_bytes > 0 {
                                format!(
                                    "{:.0}%  ({} / {})",
                                    progress * 100.0,
                                    format_mb(*downloaded_bytes),
                                    format_mb(*total_bytes)
                                )
                            } else {
                                format!("Downloaded {}", format_mb(*downloaded_bytes))
                            };
                            ui.label(
                                ui::strong_text(format!(
                                    "Updating to {} — {}",
                                    release.tag_name, status_text
                                ))
                                .size(13.5)
                                .color(p.text_primary),
                            );
                            ui.add_space(4.0);
                            ui.add(egui::ProgressBar::new(progress).text(text).animate(true));
                        }
                        UpdaterUiState::Installing { version } => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    ui::strong_text(format!(
                                        "Applying update {} and restarting...",
                                        version
                                    ))
                                    .size(13.5)
                                    .color(p.text_primary),
                                );
                            });
                        }
                        UpdaterUiState::Error(msg) => {
                            let (bg, fg) = if p.dark_mode {
                                (
                                    Color32::from_rgb(127, 29, 29),
                                    Color32::from_rgb(254, 226, 226),
                                )
                            } else {
                                (
                                    Color32::from_rgb(254, 226, 226),
                                    Color32::from_rgb(153, 27, 27),
                                )
                            };
                            egui::Frame::new()
                                .fill(bg)
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new(msg).size(13.0).color(fg));
                                    ui.add_space(6.0);
                                    if ui::compact_button(ui, "Try Again").clicked() {
                                        do_check_update = true;
                                    }
                                });
                        }
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);

                    let toggle_label = if app.show_updater_token_config {
                        "Hide Private Repository Token (Optional)"
                    } else {
                        "Private Repository Token (Optional)"
                    };
                    if ui
                        .small_button(RichText::new(toggle_label).color(p.text_secondary))
                        .clicked()
                    {
                        app.show_updater_token_config = !app.show_updater_token_config;
                    }

                    if app.show_updater_token_config {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Only needed if the GitHub repository is Private (fine-grained read-only Contents permission).",
                            )
                            .size(12.5)
                            .color(p.text_secondary),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.updater_github_token)
                                    .password(true)
                                    .hint_text("ghp_... or github_pat_...")
                                    .desired_width(220.0),
                            );
                            if ui::compact_button(ui, "Save").clicked() {
                                do_save_token = true;
                            }
                            if ui::compact_button(ui, "Clear").clicked() {
                                do_clear_token = true;
                            }
                        });
                    }
                });
            });
        });

    if modules_changed {
        app.set_enabled_modules(next_modules);
    }
    if ui_changed {
        app.save_and_apply_ui_settings(ui.ctx(), next_ui);
    }
    if do_save_token {
        app.save_updater_github_token();
    }
    if do_clear_token {
        app.updater_github_token.clear();
        app.save_updater_github_token();
    }
    if do_check_update {
        app.trigger_update_check(ui.ctx());
    }
    if let Some(release) = do_download_release {
        app.trigger_download_and_install(ui.ctx(), release);
    }
    if do_open_images_folder {
        if let Err(e) = app.images.open_folder_in_explorer() {
            app.notify_err(e);
        }
    }
    if do_change_images_folder {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Select Tool Images Folder")
            .pick_folder()
        {
            match app.images.set_images_dir(folder.clone()) {
                Ok(()) => {
                    let s = folder.display().to_string();
                    if let Err(e) = app.db.set_setting("images_dir_path", &s) {
                        app.notify_err(format!("Failed to save folder setting: {}", e));
                    } else {
                        app.notify_ok(format!("Images folder updated to {}", s));
                    }
                    app.reload_all();
                }
                Err(e) => app.notify_err(e),
            }
        }
    }
    if do_reset_images_folder {
        let default_dir = app.app_data_dir.join("images");
        match app.images.set_images_dir(default_dir.clone()) {
            Ok(()) => {
                let _ = app.db.set_setting("images_dir_path", "");
                app.notify_ok(format!(
                    "Images folder reset to {}",
                    default_dir.display()
                ));
                app.reload_all();
            }
            Err(e) => app.notify_err(e),
        }
    }
    if do_scan_images_folder {
        let snapshot: Vec<(i64, String, Vec<String>)> = app
            .all_tools
            .iter()
            .map(|t| (t.id, t.code.clone(), t.image_paths.clone()))
            .collect();
        match app.images.scan_matching_files_for_tools(&snapshot) {
            Ok(updates) => {
                let mut linked_tools = 0usize;
                let mut linked_files = 0usize;
                for (tool_id, new_list) in updates {
                    let old_len = snapshot
                        .iter()
                        .find(|(id, _, _)| *id == tool_id)
                        .map(|(_, _, l)| l.len())
                        .unwrap_or(0);
                    if let Err(e) = app.db.set_tool_images(tool_id, &new_list) {
                        app.notify_err(format!("Failed to link scanned images: {}", e));
                        return;
                    }
                    linked_tools += 1;
                    linked_files += new_list.len().saturating_sub(old_len);
                }
                app.reload_all();
                if linked_tools == 0 {
                    app.notify_ok("Scan complete — no new reference-matched images found.");
                } else {
                    app.notify_ok(format!(
                        "Linked {} new image(s) across {} tool(s).",
                        linked_files, linked_tools
                    ));
                }
            }
            Err(e) => app.notify_err(e),
        }
    }
}

fn open_external_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd.exe")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
