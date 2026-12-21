use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Stroke};

use crate::app::JigsToolsApp;
use crate::label_printer::{
    print_label_native_dialog, today_label_date, LabelFontFamily, LabelTab, PrintOutcome,
    TextAlignH, TextAlignV, RETURN_CHECKBOX_LABELS,
};
use crate::ui;

pub fn trigger_local_print(app: &mut JigsToolsApp) {
    let tech = app.return_label.technician.trim().to_string();
    if !tech.is_empty() {
        let _ = app.db.set_setting("label_last_technician", &tech);
    }

    match print_label_native_dialog(app.label_tab, &app.return_label, &app.text_only_label) {
        Ok(PrintOutcome::SentToPrinter { copies }) => {
            if copies > 1 {
                app.notify_ok(format!(
                    "Sent {} copies to Windows printer (80x30mm).",
                    copies
                ));
            } else {
                app.notify_ok("Label sent to Windows printer (80x30mm).");
            }
        }
        Ok(PrintOutcome::Cancelled) => {}
        Err(e) => {
            app.notify_err(format!("Printing failed: {}", e));
        }
    }
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    // Header Row (matching reference layout)
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                ui::strong_text("LABEL PRINTER")
                    .size(24.0 * app.ui_settings.font_scale)
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new("Configure and print custom workshop labels.")
                    .size(14.0)
                    .color(p.text_secondary),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn_bg = if p.dark_mode {
                p.accent
            } else {
                Color32::from_rgb(30, 41, 59)
            };
            if ui
                .add_sized(
                    [130.0, 40.0],
                    egui::Button::new(
                        RichText::new("Print")
                            .size(15.5)
                            .family(ui::bold_family())
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(btn_bg)
                    .corner_radius(10.0),
                )
                .clicked()
            {
                trigger_local_print(app);
            }
            ui.add_space(6.0);
            if ui
                .add_sized(
                    [110.0, 40.0],
                    egui::Button::new(
                        RichText::new("Preview")
                            .size(14.5)
                            .family(ui::bold_family())
                            .color(p.text_primary)
                            .strong(),
                    )
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.2_f32, p.border_strong))
                    .corner_radius(10.0),
                )
                .clicked()
            {
                app.show_print_preview_modal = true;
            }
        });
    });

    ui.add_space(10.0);

    // Label Type Mode Pill Selector (Return Label | Text Only)
    let pill_bg = if p.dark_mode {
        p.bg_subcard
    } else {
        Color32::from_rgb(226, 232, 240)
    };
    egui::Frame::new()
        .fill(pill_bg)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (LabelTab::ReturnLabel, "Return Label"),
                    (LabelTab::TextOnly, "Text Only"),
                ] {
                    let selected = app.label_tab == tab;
                    let fill = if selected {
                        p.bg_card
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(label)
                                    .size(14.5)
                                    .family(ui::bold_family())
                                    .color(fg)
                                    .strong(),
                            )
                            .fill(fill)
                            .stroke(if selected {
                                Stroke::new(1.0_f32, p.border)
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(8.0),
                        )
                        .clicked()
                    {
                        app.label_tab = tab;
                    }
                }
            });
        });

    ui.add_space(12.0);

    // 2-Column Workspace: Left ~62% Preview, Right ~38% Quick Reasons / Controls
    let avail_w = ui.available_width().max(700.0);
    let left_w = (avail_w * 0.62 - 8.0).max(420.0);
    let right_w = (avail_w - left_w - 14.0).max(260.0);
    let avail_h = ui.available_height().max(420.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| match app.label_tab {
                LabelTab::ReturnLabel => render_return_preview_card(app, ui, avail_h),
                LabelTab::TextOnly => render_text_only_preview_card(app, ui, avail_h),
            },
        );

        ui.add_space(10.0);

        ui.allocate_ui_with_layout(
            egui::vec2(right_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| match app.label_tab {
                LabelTab::ReturnLabel => render_quick_reasons_card(app, ui, avail_h),
                LabelTab::TextOnly => render_text_only_controls_card(app, ui, avail_h),
            },
        );
    });
}

fn render_return_preview_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(
                ui::strong_text("LABEL PREVIEW (80X30MM)")
                    .size(13.5)
                    .color(p.text_secondary),
            );
            ui.label(
                RichText::new(
                    "Click any checkbox or field on the label to fill • Outer box border is not printed",
                )
                .size(13.0)
                .color(p.text_secondary),
            );
            ui.add_space(22.0);
        });

        // Centered physical 80x30mm sticker preview (576 x 216 px = exact 8:3 ratio)
        let label_w = 576.0_f32.min((ui.available_width() - 24.0).max(340.0));
        let label_h = label_w * (30.0 / 80.0);
        let side_pad = ((ui.available_width() - label_w) * 0.5).max(0.0);

        ui.horizontal(|ui| {
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }

            // Force crisp black-on-white visuals inside the physical sticker preview regardless of app theme
            ui.scope(|ui| {
                let mut light = egui::Visuals::light();
                light.extreme_bg_color = Color32::WHITE;
                light.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::BLACK);
                light.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::BLACK);
                light.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::BLACK);
                light.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::BLACK);
                ui.ctx().set_visuals(light);

                let frame_resp = egui::Frame::new()
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.5_f32, Color32::BLACK))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(label_w - 28.0);
                        ui.set_height(label_h - 20.0);

                        ui.vertical(|ui| {
                            // 1. Header Row
                            ui.vertical_centered(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.header)
                                        .font(FontId::new(16.0, FontFamily::Monospace))
                                        .text_color(Color32::BLACK)
                                        .horizontal_align(egui::Align::Center)
                                        .frame(false)
                                        .desired_width(label_w - 40.0),
                                );
                            });

                            draw_black_divider(ui);

                            // 2. Interactive Checkboxes Row
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let spacing = ((label_w - 40.0) / 7.0 - 58.0).max(4.0);
                                for (idx, &chk_label) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
                                    let checked = &mut app.return_label.checks[idx];
                                    let lbl_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(chk_label)
                                                .font(FontId::new(13.0, FontFamily::Monospace))
                                                .color(Color32::BLACK)
                                                .strong(),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    let box_clicked = draw_label_checkbox(ui, *checked);
                                    if lbl_resp.clicked() || box_clicked {
                                        *checked = !*checked;
                                    }
                                    if idx < RETURN_CHECKBOX_LABELS.len() - 1 {
                                        ui.add_space(spacing);
                                    }
                                }
                            });
                            ui.add_space(4.0);

                            draw_black_divider(ui);

                            // 3. Reason Row
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Reason:")
                                        .font(FontId::new(14.0, FontFamily::Monospace))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.reason)
                                        .font(FontId::new(14.0, FontFamily::Monospace))
                                        .text_color(Color32::BLACK)
                                        .hint_text("...")
                                        .frame(false)
                                        .desired_width(ui.available_width()),
                                );
                            });
                            ui.add_space(10.0);

                            draw_black_divider(ui);

                            // 4. Footer Row (DATE + WORKSHOP TEC.)
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("DATE:")
                                        .font(FontId::new(13.0, FontFamily::Monospace))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.date_str)
                                        .font(FontId::new(13.0, FontFamily::Monospace))
                                        .text_color(Color32::BLACK)
                                        .frame(false)
                                        .desired_width(105.0),
                                );

                                ui.add_space(18.0);
                                ui.label(
                                    RichText::new("WORKSHOP TEC.:")
                                        .font(FontId::new(13.0, FontFamily::Monospace))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.technician)
                                        .font(FontId::new(13.0, FontFamily::Monospace))
                                        .text_color(Color32::BLACK)
                                        .hint_text("...")
                                        .frame(false)
                                        .desired_width(ui.available_width()),
                                );
                            });
                            ui.add_space(4.0);
                            // Horizontal line below Date / Workshop Tec.
                            draw_black_divider(ui);
                        });
                    });
                let _ = frame_resp;
            });

            // Restore app theme visuals immediately after the white sticker scope
            ui::apply_theme(ui.ctx(), app.ui_settings.theme, app.ui_settings.font_scale);
        });

        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            if ui::compact_button(ui, "Reset Label").clicked() {
                app.return_label.checks = [false; 7];
                app.return_label.reason.clear();
                app.return_label.date_str = today_label_date();
            }
        });
    });
}

fn draw_black_divider(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 2.0), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, Color32::BLACK),
    );
}

fn draw_label_checkbox(ui: &mut egui::Ui, checked: bool) -> bool {
    let size = 16.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::WHITE
    };
    ui.painter().rect(
        rect,
        1.5,
        bg,
        Stroke::new(1.5_f32, Color32::BLACK),
        egui::StrokeKind::Inside,
    );
    if checked {
        // Draw crisp black checkmark
        let p1 = egui::pos2(rect.left() + 3.5, rect.center().y + 0.5);
        let p2 = egui::pos2(rect.center().x - 0.8, rect.bottom() - 3.8);
        let p3 = egui::pos2(rect.right() - 3.2, rect.top() + 3.5);
        ui.painter()
            .line_segment([p1, p2], Stroke::new(2.2_f32, Color32::BLACK));
        ui.painter()
            .line_segment([p2, p3], Stroke::new(2.2_f32, Color32::BLACK));
    }
    resp.clicked()
}

fn render_quick_reasons_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.horizontal(|ui| {
            ui.label(
                ui::strong_text("QUICK REASONS")
                    .size(16.0)
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if app.manage_quick_reasons {
                    "Done"
                } else {
                    "Manage"
                };
                if ui::compact_button(ui, lbl).clicked() {
                    app.manage_quick_reasons = !app.manage_quick_reasons;
                }
            });
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        if app.manage_quick_reasons {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.new_quick_reason_input)
                        .hint_text("New quick reason...")
                        .desired_width((ui.available_width() - 90.0).max(120.0)),
                );
                if ui::primary_compact_button(ui, "Add").clicked() {
                    let txt = app.new_quick_reason_input.clone();
                    match app.db.add_quick_reason(&txt) {
                        Ok(_) => {
                            app.new_quick_reason_input.clear();
                            app.notify_ok("Added quick reason.");
                            app.reload_all();
                        }
                        Err(e) => app.notify_err(e),
                    }
                }
            });
            ui.add_space(4.0);
            if ui::compact_button(ui, "Restore 16 Defaults").clicked() {
                match app.db.restore_default_quick_reasons() {
                    Ok(()) => {
                        app.notify_ok("Restored default 16 quick reasons.");
                        app.reload_all();
                    }
                    Err(e) => app.notify_err(e),
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
        }

        let mut selected_reason: Option<String> = None;
        let mut delete_id: Option<i64> = None;

        let list_h = (avail_h - if app.manage_quick_reasons { 170.0 } else { 90.0 }).max(200.0);
        egui::ScrollArea::vertical()
            .id_salt("quick_reasons_scroll")
            .max_height(list_h)
            .show(ui, |ui| {
                for (id, reason) in &app.quick_reasons {
                    let is_active = app.return_label.reason.trim() == reason.trim();
                    let row_fill = if is_active {
                        p.bg_selected
                    } else {
                        Color32::TRANSPARENT
                    };
                    let row_stroke = if is_active {
                        Stroke::new(1.0_f32, p.accent)
                    } else {
                        Stroke::NONE
                    };

                    ui::highlight_frame(row_stroke.color, row_fill)
                        .stroke(row_stroke)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(reason)
                                            .size(14.5)
                                            .color(if is_active {
                                                p.accent_text
                                            } else {
                                                p.text_primary
                                            })
                                            .strong(),
                                    )
                                    .wrap()
                                    .sense(egui::Sense::click()),
                                );
                                if resp.clicked() {
                                    selected_reason = Some(reason.clone());
                                }
                                if app.manage_quick_reasons {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui::danger_compact_button(ui, "X").clicked() {
                                                delete_id = Some(*id);
                                            }
                                        },
                                    );
                                }
                            });
                        });
                    ui.add_space(2.0);
                }
            });

        if let Some(reason) = selected_reason {
            app.return_label.reason = reason;
        }
        if let Some(id) = delete_id {
            match app.db.delete_quick_reason(id) {
                Ok(()) => app.reload_all(),
                Err(e) => app.notify_err(e),
            }
        }
    });
}

fn render_text_only_preview_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(
                ui::strong_text("LABEL PREVIEW (80X30MM)")
                    .size(13.5)
                    .color(p.text_secondary),
            );
            ui.label(
                RichText::new("Live layout preview • Outer border is not printed")
                    .size(13.0)
                    .color(p.text_secondary),
            );
            ui.add_space(22.0);
        });

        let label_w = 576.0_f32.min((ui.available_width() - 24.0).max(340.0));
        let label_h = label_w * (30.0 / 80.0);
        let side_pad = ((ui.available_width() - label_w) * 0.5).max(0.0);

        ui.horizontal(|ui| {
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }

            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(label_w, label_h), egui::Sense::hover());
            let painter = ui.painter_at(rect);

            // White sticker surface with dashed screen guide border
            painter.rect(
                rect,
                2.0,
                Color32::WHITE,
                Stroke::new(1.5_f32, Color32::from_rgb(100, 116, 139)),
                egui::StrokeKind::Inside,
            );

            let inner = rect.shrink2(egui::vec2(14.0, 10.0));
            let is_placeholder = app.text_only_label.text.trim().is_empty();
            let display_text = if is_placeholder {
                "Enter custom label text on the right..."
            } else {
                app.text_only_label.text.as_str()
            };

            let family = match app.text_only_label.font_family {
                LabelFontFamily::Monospace => FontFamily::Monospace,
                _ => {
                    if app.text_only_label.bold {
                        ui::bold_family()
                    } else {
                        FontFamily::Proportional
                    }
                }
            };

            // Scale pt to preview canvas (~1.85 px per pt at 576px width for 80mm)
            let preview_px = (app.text_only_label.font_size_pt * (label_w / 302.0)).clamp(10.0, 96.0);
            let font_id = FontId::new(preview_px, family);
            let text_color = if is_placeholder {
                Color32::from_rgb(148, 163, 184)
            } else {
                Color32::BLACK
            };

            let galley = painter.layout(
                display_text.to_string(),
                font_id,
                text_color,
                inner.width(),
            );

            let g_size = galley.size();
            let x = match app.text_only_label.align_h {
                TextAlignH::Left => inner.left(),
                TextAlignH::Center => inner.center().x - g_size.x * 0.5,
                TextAlignH::Right => inner.right() - g_size.x,
            };
            let y = match app.text_only_label.align_v {
                TextAlignV::Top => inner.top(),
                TextAlignV::Middle => inner.center().y - g_size.y * 0.5,
                TextAlignV::Bottom => inner.bottom() - g_size.y,
            };

            let text_pos = egui::pos2(x.max(inner.left()), y.max(inner.top()));
            painter.galley(text_pos, galley.clone(), text_color);

            if app.text_only_label.underline && !is_placeholder {
                for row in &galley.rows {
                    let row_rect = row.rect.translate(text_pos.to_vec2());
                    painter.line_segment(
                        [
                            egui::pos2(row_rect.left(), row_rect.bottom() - 1.0),
                            egui::pos2(row_rect.right(), row_rect.bottom() - 1.0),
                        ],
                        Stroke::new((preview_px * 0.08).max(1.2), text_color),
                    );
                }
            }
        });

        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(format!(
                    "Font: {} • {:.0} pt • {} / {}{}{}{}",
                    app.text_only_label.font_family.label(),
                    app.text_only_label.font_size_pt,
                    app.text_only_label.align_h.label(),
                    app.text_only_label.align_v.label(),
                    if app.text_only_label.bold { " • Bold" } else { "" },
                    if app.text_only_label.italic { " • Italic" } else { "" },
                    if app.text_only_label.underline { " • Underline" } else { "" },
                ))
                .size(13.5)
                .color(p.text_secondary),
            );
        });
    });
}

fn render_text_only_controls_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.horizontal(|ui| {
            ui.label(
                ui::strong_text("TEXT & FONT SETTINGS")
                    .size(16.0)
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::compact_button(ui, "Clear Text").clicked() {
                    app.text_only_label.text.clear();
                }
            });
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("text_only_controls_scroll")
            .show(ui, |ui| {
                ui.label(
                    ui::strong_text("Label Text:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::multiline(&mut app.text_only_label.text)
                        .hint_text("Type custom label text here (multi-line supported)...")
                        .desired_rows(4)
                        .desired_width(ui.available_width()),
                );

                ui.add_space(12.0);
                ui.label(
                    ui::strong_text("Font Family:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                egui::ComboBox::from_id_salt("text_only_font_family")
                    .selected_text(app.text_only_label.font_family.label())
                    .width(ui.available_width().min(260.0))
                    .show_ui(ui, |ui| {
                        for ff in LabelFontFamily::ALL {
                            ui.selectable_value(
                                &mut app.text_only_label.font_family,
                                *ff,
                                ff.label(),
                            );
                        }
                    });

                ui.add_space(12.0);
                ui.label(
                    ui::strong_text("Font Size (pt):")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Slider::new(&mut app.text_only_label.font_size_pt, 8.0..=42.0)
                        .suffix(" pt")
                        .step_by(1.0),
                );
                ui.horizontal_wrapped(|ui| {
                    for pt in [10.0_f32, 12.0, 14.0, 18.0, 24.0, 32.0] {
                        let sel = (app.text_only_label.font_size_pt - pt).abs() < 0.5;
                        if ui
                            .selectable_label(sel, format!("{} pt", pt as i32))
                            .clicked()
                        {
                            app.text_only_label.font_size_pt = pt;
                        }
                    }
                });

                ui.add_space(12.0);
                ui.label(
                    ui::strong_text("Font Style:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut app.text_only_label.bold, "Bold");
                    ui.checkbox(&mut app.text_only_label.italic, "Italic (on print)");
                    ui.checkbox(&mut app.text_only_label.underline, "Underline");
                });

                ui.add_space(12.0);
                ui.label(
                    ui::strong_text("Horizontal Alignment:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for h in TextAlignH::ALL {
                        ui.selectable_value(&mut app.text_only_label.align_h, *h, h.label());
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    ui::strong_text("Vertical Alignment:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for v in TextAlignV::ALL {
                        ui.selectable_value(&mut app.text_only_label.align_v, *v, v.label());
                    }
                });
            });
    });
}

pub fn render_print_preview_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    if !app.show_print_preview_modal {
        return;
    }

    let mut keep_open = true;
    let mut trigger_print = false;

    egui::Window::new("Print Preview (80x30mm — Exact Printed Output)")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Zoom:")
                        .size(13.5)
                        .strong()
                        .color(p.text_primary),
                );
                for (val, label) in [(1.0_f32, "100%"), (1.25_f32, "125%"), (1.5_f32, "150%")] {
                    let sel = (app.print_preview_zoom - val).abs() < 0.05;
                    if ui.selectable_label(sel, label).clicked() {
                        app.print_preview_zoom = val;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("No outer box border • Actual printer output")
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                });
            });

            ui.add_space(8.0);

            let zoom = app.print_preview_zoom.clamp(0.8, 1.8);
            let label_w = 480.0 * zoom;
            let label_h = 180.0 * zoom;

            // Desk stage so white borderless sticker edges are easy to inspect
            egui::Frame::new()
                .fill(Color32::from_rgb(203, 213, 225))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(24))
                .show(ui, |ui| {
                    let (paper, _) = ui.allocate_exact_size(
                        egui::vec2(label_w, label_h),
                        egui::Sense::hover(),
                    );
                    let painter = ui.painter_at(paper);

                    // Subtle paper shadow (not printed)
                    let shadow = paper.translate(egui::vec2(3.0, 4.0));
                    painter.rect_filled(shadow, 0.0, Color32::from_rgba_unmultiplied(15, 23, 42, 45));
                    // Pure white borderless 80x30mm sticker
                    painter.rect_filled(paper, 0.0, Color32::WHITE);

                    match app.label_tab {
                        LabelTab::ReturnLabel => {
                            draw_return_label_exact_preview(&painter, paper, zoom, &app.return_label);
                        }
                        LabelTab::TextOnly => {
                            draw_text_only_exact_preview(&painter, paper, zoom, &app.text_only_label);
                        }
                    }
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Select Printer & Print...").clicked() {
                    trigger_print = true;
                }
                if ui.button("Close").clicked() {
                    keep_open = false;
                }
            });
        });

    if trigger_print {
        trigger_local_print(app);
    }
    if !keep_open {
        app.show_print_preview_modal = false;
    }
}

fn draw_return_label_exact_preview(
    painter: &egui::Painter,
    paper: egui::Rect,
    zoom: f32,
    ret: &crate::label_printer::ReturnLabelState,
) {
    let pad_x = (paper.width() * 2.2) / 80.0;
    let pad_top = (paper.height() * 1.2) / 30.0;
    let pad_bot = (paper.height() * 1.4) / 30.0;

    let left = paper.left() + pad_x;
    let right = paper.right() - pad_x;
    let top = paper.top() + pad_top;
    let bottom = paper.bottom() - pad_bot;
    let inner_w = right - left;
    let inner_h = bottom - top;

    let y0 = top;
    let y1 = top + inner_h * 0.22;
    let y2 = top + inner_h * 0.48;
    let y3 = top + inner_h * 0.75;
    let y4 = bottom;

    let line_stroke = Stroke::new((1.1_f32 * zoom).max(1.0_f32), Color32::BLACK);
    let box_stroke = Stroke::new((1.2_f32 * zoom).max(1.0_f32), Color32::BLACK);
    let chk_stroke = Stroke::new((1.9_f32 * zoom).max(1.5_f32), Color32::BLACK);

    // 1. Header
    let hdr_font = FontId::new(14.5 * zoom, FontFamily::Monospace);
    painter.text(
        egui::pos2((left + right) * 0.5, (y0 + y1) * 0.5),
        egui::Align2::CENTER_CENTER,
        ret.header.trim(),
        hdr_font,
        Color32::BLACK,
    );
    painter.line_segment([egui::pos2(left, y1), egui::pos2(right, y1)], line_stroke);

    // 2. Checkboxes Row
    let chk_font = FontId::new(11.5 * zoom, FontFamily::Monospace);
    let box_sz = ((paper.height() * 3.0) / 30.0).clamp(10.0, (y2 - y1) * 0.65);
    let lbl_gap = 4.0 * zoom;
    let mut item_widths = [0.0_f32; 7];
    let mut total_w = 0.0_f32;
    let mut galleys = Vec::with_capacity(7);
    for (i, &lbl) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
        let g = painter.layout_no_wrap(lbl.to_string(), chk_font.clone(), Color32::BLACK);
        item_widths[i] = g.size().x + lbl_gap + box_sz;
        total_w += item_widths[i];
        galleys.push(g);
    }
    let gap = ((inner_w - total_w) / 6.0).max(2.0);
    let cy = (y1 + y2) * 0.5;
    let mut cx = left;
    for (i, g) in galleys.into_iter().enumerate() {
        let lw = g.size().x;
        let lh = g.size().y;
        painter.galley(egui::pos2(cx, cy - lh * 0.5), g, Color32::BLACK);
        let bx = cx + lw + lbl_gap;
        let box_rect = egui::Rect::from_min_size(
            egui::pos2(bx, cy - box_sz * 0.5),
            egui::vec2(box_sz, box_sz),
        );
        painter.rect_stroke(box_rect, 0.0, box_stroke, egui::StrokeKind::Inside);
        if ret.checks[i] {
            let p1 = egui::pos2(box_rect.left() + box_sz * 0.22, box_rect.top() + box_sz * 0.54);
            let p2 = egui::pos2(box_rect.left() + box_sz * 0.44, box_rect.top() + box_sz * 0.78);
            let p3 = egui::pos2(box_rect.left() + box_sz * 0.82, box_rect.top() + box_sz * 0.24);
            painter.line_segment([p1, p2], chk_stroke);
            painter.line_segment([p2, p3], chk_stroke);
        }
        cx += item_widths[i] + gap;
    }
    painter.line_segment([egui::pos2(left, y2), egui::pos2(right, y2)], line_stroke);

    // 3. Reason Row + Horizontal line below Reason
    let r_font = FontId::new(12.5 * zoom, FontFamily::Monospace);
    let reason_line = format!("Reason: {}", ret.reason.trim());
    painter.text(
        egui::pos2(left, (y2 + y3) * 0.5),
        egui::Align2::LEFT_CENTER,
        reason_line,
        r_font,
        Color32::BLACK,
    );
    painter.line_segment([egui::pos2(left, y3), egui::pos2(right, y3)], line_stroke);

    // 4. Footer Row (DATE + WORKSHOP TEC.) + Horizontal line below Date
    let f_font = FontId::new(11.5 * zoom, FontFamily::Monospace);
    let date_text = format!("DATE: {}", ret.date_str.trim());
    let tech_text = format!("WORKSHOP TEC.: {}", ret.technician.trim());
    painter.text(
        egui::pos2(left, (y3 + y4) * 0.5),
        egui::Align2::LEFT_CENTER,
        date_text,
        f_font.clone(),
        Color32::BLACK,
    );
    painter.text(
        egui::pos2(left + inner_w * 0.47, (y3 + y4) * 0.5),
        egui::Align2::LEFT_CENTER,
        tech_text,
        f_font,
        Color32::BLACK,
    );
    painter.line_segment([egui::pos2(left, y4), egui::pos2(right, y4)], line_stroke);
}

fn draw_text_only_exact_preview(
    painter: &egui::Painter,
    paper: egui::Rect,
    _zoom: f32,
    txt: &crate::label_printer::TextOnlyLabelState,
) {
    let pad_x = (paper.width() * 2.5) / 80.0;
    let pad_y = (paper.height() * 1.8) / 30.0;
    let inner = paper.shrink2(egui::vec2(pad_x, pad_y));
    if txt.text.is_empty() {
        return;
    }
    let family = match txt.font_family {
        LabelFontFamily::Monospace => FontFamily::Monospace,
        _ => {
            if txt.bold {
                ui::bold_family()
            } else {
                FontFamily::Proportional
            }
        }
    };
    let px = (txt.font_size_pt * (paper.width() / 226.77)).clamp(8.0, 96.0);
    let galley = painter.layout(
        txt.text.clone(),
        FontId::new(px, family),
        Color32::BLACK,
        inner.width(),
    );
    let g_size = galley.size();
    let x = match txt.align_h {
        TextAlignH::Left => inner.left(),
        TextAlignH::Center => inner.center().x - g_size.x * 0.5,
        TextAlignH::Right => inner.right() - g_size.x,
    };
    let y = match txt.align_v {
        TextAlignV::Top => inner.top(),
        TextAlignV::Middle => inner.center().y - g_size.y * 0.5,
        TextAlignV::Bottom => inner.bottom() - g_size.y,
    };
    let pos = egui::pos2(x.max(inner.left()), y.max(inner.top()));
    painter.galley(pos, galley.clone(), Color32::BLACK);
    if txt.underline {
        for row in &galley.rows {
            let rr = row.rect.translate(pos.to_vec2());
            painter.line_segment(
                [
                    egui::pos2(rr.left(), rr.bottom() - 1.0),
                    egui::pos2(rr.right(), rr.bottom() - 1.0),
                ],
                Stroke::new((px * 0.08).max(1.0_f32), Color32::BLACK),
            );
        }
    }
}
