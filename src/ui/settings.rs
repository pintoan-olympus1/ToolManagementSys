use eframe::egui::{self, Color32, RichText};

use crate::app::JigsToolsApp;
use crate::ui::{self, FontTypeface, FontWeightMode, ThemeMode, UiSettings};
use crate::updater::{self, ReleaseInfo, UpdaterUiState};

fn format_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Settings").color(p.text_primary));
        ui.label(
            RichText::new(
                "Customize appearance, typography, and check for new application releases on GitHub",
            )
            .size(14.0)
            .color(p.text_secondary),
        );
    });
    ui.add_space(10.0);

    let mut next = app.ui_settings;
    let mut changed = false;

    let updater_state = app.updater_state.clone();
    let mut do_check_update = false;
    let mut do_download_release: Option<ReleaseInfo> = None;
    let mut do_save_token = false;
    let mut do_clear_token = false;

    egui::ScrollArea::vertical()
        .id_salt("settings_scroll")
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // Left Column: Theme + Font Settings
                ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Appearance & Theme")
                            .size(17.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Choose the color scheme for all screens, tables, and alerts.")
                            .size(13.5)
                            .color(p.text_secondary),
                    );
                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        let light_selected = next.theme == ThemeMode::Light;
                        let dark_selected = next.theme == ThemeMode::Dark;

                        if ui
                            .selectable_label(
                                light_selected,
                                ui::strong_text("Light Theme (High-Contrast Industrial)")
                                    .color(p.text_primary),
                            )
                            .clicked()
                        {
                            next.theme = ThemeMode::Light;
                            changed = true;
                        }
                        if ui
                            .selectable_label(
                                dark_selected,
                                ui::strong_text("Dark Theme (High-Contrast Slate)")
                                    .color(p.text_primary),
                            )
                            .clicked()
                        {
                            next.theme = ThemeMode::Dark;
                            changed = true;
                        }
                    });
                });

                cols[0].add_space(12.0);

                ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Typography & Font Settings")
                            .size(17.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Adjust font family, stroke thickness, and text zoom for maximum clarity.",
                        )
                        .size(13.5)
                        .color(p.text_secondary),
                    );
                    ui.add_space(12.0);

                    // Font Typeface
                    ui.label(
                        ui::strong_text("Font Type (Typeface):")
                            .size(14.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("settings_typeface_combo")
                            .selected_text(next.typeface.label())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for tf in FontTypeface::ALL {
                                    if ui
                                        .selectable_value(&mut next.typeface, *tf, tf.label())
                                        .clicked()
                                    {
                                        changed = true;
                                    }
                                }
                            });

                        for tf in FontTypeface::ALL {
                            if ui
                                .selectable_label(next.typeface == *tf, tf.label())
                                .clicked()
                            {
                                next.typeface = *tf;
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // Font Weight / Thickness
                    ui.label(
                        ui::strong_text("Font Thickness (Weight):")
                            .size(14.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for w in FontWeightMode::ALL {
                            if ui
                                .selectable_label(next.weight == *w, w.label())
                                .clicked()
                            {
                                next.weight = *w;
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // Font Size / Scale
                    ui.label(
                        ui::strong_text("Font Size / Scale:")
                            .size(14.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(6.0);

                    let mut scale_pct = (next.font_scale * 100.0).round() as i32;
                    ui.horizontal(|ui| {
                        if ui::compact_button(ui, "A-").clicked() {
                            next.font_scale = (next.font_scale - 0.10).max(0.85);
                            changed = true;
                        }
                        if ui
                            .add(
                                egui::Slider::new(&mut scale_pct, 85..=135)
                                    .suffix("%")
                                    .step_by(5.0),
                            )
                            .changed()
                        {
                            next.font_scale = (scale_pct as f32 / 100.0).clamp(0.85, 1.35);
                            changed = true;
                        }
                        if ui::compact_button(ui, "A+").clicked() {
                            next.font_scale = (next.font_scale + 0.10).min(1.35);
                            changed = true;
                        }
                        if ui::compact_button(ui, "Reset 100%").clicked() {
                            next.font_scale = 1.0;
                            changed = true;
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Presets:")
                                .size(13.5)
                                .color(p.text_secondary),
                        );
                        for pct in [90, 100, 110, 120, 130] {
                            let val = pct as f32 / 100.0;
                            let is_cur = (next.font_scale - val).abs() < 0.025;
                            if ui
                                .selectable_label(is_cur, format!("{}%", pct))
                                .clicked()
                            {
                                next.font_scale = val;
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(10.0);
                    if ui::compact_button(ui, "Reset All Appearance Settings to Default").clicked() {
                        next = UiSettings::default();
                        changed = true;
                    }
                });

                // Right Column: Application Version & Updates + Live Preview
                ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Application Version & Updates")
                            .size(17.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Installed Version:")
                                .size(13.5)
                                .color(p.text_secondary),
                        );
                        ui::code_badge(ui, &format!("v{}", updater::CURRENT_VERSION));
                        ui.label(
                            RichText::new(format!("•  Repository: {}", updater::GITHUB_REPO))
                                .size(13.0)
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
                        if ui::compact_button(ui, "Open GitHub Releases").clicked() {
                            let _ = webbrowser::open(updater::GITHUB_RELEASES_WEB_URL);
                        }
                    });

                    ui.add_space(10.0);

                    match &updater_state {
                        UpdaterUiState::Idle => {
                            ui.label(
                                RichText::new(
                                    "Click 'Check for Updates' to check GitHub Releases for a newer version. No background checks run on startup.",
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
                                            "You are running the latest version (v{})  •  Checked at {}",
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
                                            "Download & Install Update ({})",
                                            info.tag_name
                                        ),
                                    )
                                    .clicked()
                                    {
                                        do_download_release = Some(info.clone());
                                    }
                                    if ui::compact_button(ui, "View Release Notes").clicked() {
                                        let _ = webbrowser::open(&info.html_url);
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
                                "Only needed if the GitHub repository is Private. Enter a fine-grained read-only token with Contents: Read access.",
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
                                    .desired_width(240.0),
                            );
                            if ui::compact_button(ui, "Save Token").clicked() {
                                do_save_token = true;
                            }
                            if ui::compact_button(ui, "Clear").clicked() {
                                do_clear_token = true;
                            }
                        });
                    }
                });

                cols[1].add_space(12.0);

                ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        ui::strong_text("Live Preview")
                            .size(17.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Active: {}  •  {}  •  {}  •  {:.0}%",
                            match next.theme {
                                ThemeMode::Light => "Light Theme",
                                ThemeMode::Dark => "Dark Theme",
                            },
                            next.typeface.label(),
                            next.weight.label(),
                            next.font_scale * 100.0
                        ))
                        .size(13.5)
                        .color(p.accent_text),
                    );

                    ui.add_space(12.0);
                    ui::subcard_frame(ui, false).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.heading(RichText::new("Sample Section Heading").color(p.text_primary));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Optical Alignment Jig used in WS-001 and WS-003. Body text readability and contrast update immediately when you adjust settings on the left.")
                                .color(p.text_primary),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui::code_badge(ui, "WS-001");
                            ui.label(
                                ui::strong_text("JIG-ALN-190 — $425.00").color(p.text_primary),
                            );
                            ui::alert_badge(ui, None);
                            ui::alert_badge(ui, Some(crate::models::AlertLevel::LowStock));
                            ui::alert_badge(ui, Some(crate::models::AlertLevel::OutOfStock));
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            let _ = ui::primary_button(ui, "Primary Action");
                            let _ = ui::compact_button(ui, "Secondary Action");
                            let _ = ui::success_compact_button(ui, "Fulfill -> Bench");
                            let _ = ui::danger_compact_button(ui, "Delete");
                        });
                    });

                    ui.add_space(12.0);
                    ui::subcard_frame(ui, true).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            ui::strong_text("Selected Card Highlight Preview")
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new(
                                "Secondary metadata text: Central: 6 (Rack A-01) | Bench: 2",
                            )
                            .size(13.5)
                            .color(p.text_secondary),
                        );
                    });
                });
            });
        });

    if changed {
        app.save_and_apply_ui_settings(ui.ctx(), next);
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
}
