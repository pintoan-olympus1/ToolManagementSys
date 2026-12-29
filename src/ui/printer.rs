use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Stroke};

use crate::app::JigsToolsApp;
use crate::label_printer::{
    format_mm_value, print_label_native_dialog, today_label_date, LabelFontFamily,
    LabelFontWeight, LabelLineThickness, LabelTab, PositionLabelState, PositionQrMode,
    PositionTier, PrintOutcome, ReturnLabelFontSettings, TextAlignH, TextAlignV,
    MAX_PTOUCH_LENGTH_MM, MAX_PTOUCH_TAPE_MM, MIN_PTOUCH_LENGTH_MM, MIN_PTOUCH_TAPE_MM,
    RETURN_CHECKBOX_LABELS,
};
use crate::models::{CentralPosition, WorkbenchPosition};
use crate::ui;

fn resolve_preview_egui_family(
    family: LabelFontFamily,
    weight: LabelFontWeight,
    zebra_boost: bool,
) -> FontFamily {
    match family {
        LabelFontFamily::Monospace => FontFamily::Monospace,
        LabelFontFamily::ArialBlack => ui::heavy_family(),
        _ => {
            if weight == LabelFontWeight::Heavy && zebra_boost {
                ui::heavy_family()
            } else if weight != LabelFontWeight::Normal {
                ui::bold_family()
            } else {
                FontFamily::Proportional
            }
        }
    }
}

pub fn trigger_local_print(app: &mut JigsToolsApp) {
    let tech = app.return_label.technician.trim().to_string();
    if !tech.is_empty() {
        let _ = app.db.set_setting("label_last_technician", &tech);
    }

    let preferred = if app.label_tab.is_ptouch() {
        app.printer_name_jig.as_deref()
    } else {
        app.printer_name_return.as_deref()
    };

    match print_label_native_dialog(
        app.label_tab,
        &app.return_label,
        &app.return_label_font,
        &app.jig_label,
        &app.position_label,
        &app.text_only_label,
        preferred,
    ) {
        Ok(PrintOutcome::SentToPrinter {
            copies,
            printer_name,
            driver_size_warning,
        }) => {
            // Remember the chosen printer separately for Jig/Position (P-Touch Cube) vs Return/Text (Zebra)
            if let Some(pname) = printer_name {
                if app.label_tab.is_ptouch() {
                    app.set_printer_name_jig(Some(pname));
                } else {
                    app.set_printer_name_return(Some(pname));
                }
            }
            if let Some(warn) = driver_size_warning {
                app.notify_err(warn);
            } else {
                let size_lbl = if app.label_tab.is_ptouch() {
                    app.jig_label.format_dims()
                } else {
                    "80x30mm".to_string()
                };
                if copies > 1 {
                    app.notify_ok(format!(
                        "Sent {} copies to Windows printer ({}).",
                        copies, size_lbl
                    ));
                } else {
                    app.notify_ok(format!("Label sent to Windows printer ({}).", size_lbl));
                }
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
                    (LabelTab::JigLabel, "Jig Label"),
                    (LabelTab::PositionLabel, "Position Label"),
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
                LabelTab::JigLabel => render_jig_label_preview_card(app, ui, avail_h),
                LabelTab::PositionLabel => render_position_label_preview_card(app, ui, avail_h),
                LabelTab::TextOnly => render_text_only_preview_card(app, ui, avail_h),
            },
        );

        ui.add_space(10.0);

        ui.allocate_ui_with_layout(
            egui::vec2(right_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| match app.label_tab {
                LabelTab::ReturnLabel => render_quick_reasons_card(app, ui, avail_h),
                LabelTab::JigLabel => render_jig_label_controls_card(app, ui, avail_h),
                LabelTab::PositionLabel => render_position_label_controls_card(app, ui, avail_h),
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

        let ret_font = app.return_label_font;
        let preview_family = resolve_preview_egui_family(
            ret_font.font_family,
            ret_font.weight,
            ret_font.zebra_boost,
        );
        let f_scale = ret_font.size_scale.clamp(0.80, 1.30);
        let div_px = ret_font.line_thickness.preview_px();
        let chk_box_stroke_px = (div_px * 1.1).max(1.2_f32);
        let chk_mark_stroke_px = (div_px * 1.45).max(1.8_f32);
        let hdr_px = (15.5 * f_scale).clamp(12.5, 19.5);
        let chk_px = (12.0 * f_scale).clamp(10.0, 13.5);
        let reason_px = (13.5 * f_scale).clamp(11.0, 16.5);
        let foot_px = (12.5 * f_scale).clamp(10.5, 15.0);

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
                                        .font(FontId::new(hdr_px, preview_family.clone()))
                                        .text_color(Color32::BLACK)
                                        .horizontal_align(egui::Align::Center)
                                        .frame(false)
                                        .desired_width(label_w - 40.0),
                                );
                            });

                            draw_black_divider(ui, div_px);

                            // 2. Interactive Checkboxes Row
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let spacing = ((label_w - 40.0) / 7.0 - (54.0 + chk_px * 0.6)).max(2.0);
                                for (idx, &chk_label) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
                                    let checked = &mut app.return_label.checks[idx];
                                    let lbl_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(chk_label)
                                                .font(FontId::new(chk_px, preview_family.clone()))
                                                .color(Color32::BLACK)
                                                .strong(),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    let box_clicked = draw_label_checkbox(
                                        ui,
                                        *checked,
                                        chk_box_stroke_px,
                                        chk_mark_stroke_px,
                                    );
                                    if lbl_resp.clicked() || box_clicked {
                                        *checked = !*checked;
                                    }
                                    if idx < RETURN_CHECKBOX_LABELS.len() - 1 {
                                        ui.add_space(spacing);
                                    }
                                }
                            });
                            ui.add_space(4.0);

                            draw_black_divider(ui, div_px);

                            // 3. Reason Row
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Reason:")
                                        .font(FontId::new(reason_px, preview_family.clone()))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.reason)
                                        .font(FontId::new(reason_px, preview_family.clone()))
                                        .text_color(Color32::BLACK)
                                        .hint_text("...")
                                        .frame(false)
                                        .desired_width(ui.available_width()),
                                );
                            });
                            ui.add_space(8.0);

                            draw_black_divider(ui, div_px);

                            // 4. Footer Row (DATE + WORKSHOP TEC.)
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("DATE:")
                                        .font(FontId::new(foot_px, preview_family.clone()))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.date_str)
                                        .font(FontId::new(foot_px, preview_family.clone()))
                                        .text_color(Color32::BLACK)
                                        .frame(false)
                                        .desired_width(110.0),
                                );

                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new("WORKSHOP TEC.:")
                                        .font(FontId::new(foot_px, preview_family.clone()))
                                        .color(Color32::BLACK)
                                        .strong(),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.return_label.technician)
                                        .font(FontId::new(foot_px, preview_family.clone()))
                                        .text_color(Color32::BLACK)
                                        .hint_text("...")
                                        .frame(false)
                                        .desired_width(ui.available_width()),
                                );
                            });
                            ui.add_space(4.0);
                            // Horizontal line below Date / Workshop Tec.
                            draw_black_divider(ui, div_px);
                        });
                    });
                let _ = frame_resp;
            });

            // Restore app theme visuals immediately after the white sticker scope
            ui::apply_theme(ui.ctx(), app.ui_settings.theme, app.ui_settings.font_scale);
        });

        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            if ui::compact_button(ui, "Reset Label").clicked() {
                app.return_label.checks = [false; 7];
                app.return_label.reason.clear();
                app.return_label.date_str = today_label_date();
            }
        });

        ui.add_space(14.0);

        // In-tab Zebra Thermal & Font Settings panel
        let mut font_changed = false;
        ui::subcard_frame(ui, false).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("FONT & ZEBRA THERMAL SETTINGS")
                        .size(13.5)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::compact_button(ui, "Reset Defaults").clicked() {
                        app.return_label_font = ReturnLabelFontSettings::default();
                        font_changed = true;
                    }
                });
            });
            ui.add_space(6.0);

            egui::Grid::new("ret_label_font_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Font:").strong().color(p.text_primary));
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("ret_label_font_combo")
                            .selected_text(app.return_label_font.font_family.label())
                            .width(215.0)
                            .show_ui(ui, |ui| {
                                for ff in LabelFontFamily::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut app.return_label_font.font_family,
                                            *ff,
                                            ff.label(),
                                        )
                                        .clicked()
                                    {
                                        font_changed = true;
                                    }
                                }
                            });

                        ui.separator();
                        ui.label(RichText::new("Thickness:").strong().color(p.text_primary));
                        for w in LabelFontWeight::ALL {
                            if ui
                                .selectable_label(app.return_label_font.weight == *w, w.label())
                                .clicked()
                            {
                                app.return_label_font.weight = *w;
                                font_changed = true;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(RichText::new("Size:").strong().color(p.text_primary));
                    ui.horizontal_wrapped(|ui| {
                        let mut pct = (app.return_label_font.size_scale * 100.0).round() as i32;
                        if ui
                            .add(
                                egui::Slider::new(&mut pct, 80..=130)
                                    .suffix("%")
                                    .step_by(5.0),
                            )
                            .changed()
                        {
                            app.return_label_font.size_scale =
                                (pct as f32 / 100.0).clamp(0.80, 1.30);
                            font_changed = true;
                        }

                        ui.separator();
                        ui.label(RichText::new("Lines:").strong().color(p.text_primary));
                        for lt in LabelLineThickness::ALL {
                            if ui
                                .selectable_label(
                                    app.return_label_font.line_thickness == *lt,
                                    lt.label(),
                                )
                                .clicked()
                            {
                                app.return_label_font.line_thickness = *lt;
                                font_changed = true;
                            }
                        }
                    });
                    ui.end_row();
                });

            ui.add_space(6.0);
            if ui
                .checkbox(
                    &mut app.return_label_font.zebra_boost,
                    "Zebra Thermal Boost (crisp 1-bit non-antialiased + extra dark strokes)",
                )
                .changed()
            {
                font_changed = true;
            }
        });

        if font_changed {
            app.save_return_label_font_settings();
        }
    });
}

fn draw_black_divider(ui: &mut egui::Ui, stroke_px: f32) {
    let w = ui.available_width();
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(w, stroke_px.max(2.0)), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(stroke_px.max(1.0_f32), Color32::BLACK),
    );
}

fn draw_label_checkbox(
    ui: &mut egui::Ui,
    checked: bool,
    box_stroke_px: f32,
    chk_stroke_px: f32,
) -> bool {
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
        Stroke::new(box_stroke_px.max(1.2_f32), Color32::BLACK),
        egui::StrokeKind::Inside,
    );
    if checked {
        // Draw crisp black checkmark
        let p1 = egui::pos2(rect.left() + 3.5, rect.center().y + 0.5);
        let p2 = egui::pos2(rect.center().x - 0.8, rect.bottom() - 3.8);
        let p3 = egui::pos2(rect.right() - 3.2, rect.top() + 3.5);
        ui.painter()
            .line_segment([p1, p2], Stroke::new(chk_stroke_px.max(1.8_f32), Color32::BLACK));
        ui.painter()
            .line_segment([p2, p3], Stroke::new(chk_stroke_px.max(1.8_f32), Color32::BLACK));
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

            let family = resolve_preview_egui_family(
                app.text_only_label.font_family,
                app.text_only_label.weight,
                app.text_only_label.zebra_boost,
            );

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
                    "Font: {} • {:.0} pt • {} • {} / {}{}{}{}",
                    app.text_only_label.font_family.label(),
                    app.text_only_label.font_size_pt,
                    app.text_only_label.weight.label(),
                    app.text_only_label.align_h.label(),
                    app.text_only_label.align_v.label(),
                    if app.text_only_label.zebra_boost { " • Zebra Boost" } else { "" },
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
                    ui::strong_text("Font Thickness (Weight):")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for w in LabelFontWeight::ALL {
                        ui.selectable_value(&mut app.text_only_label.weight, *w, w.label());
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    ui::strong_text("Style & Thermal:")
                        .size(14.0)
                        .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut app.text_only_label.zebra_boost, "Zebra Thermal Boost");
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

    let modal_title = if app.label_tab.is_ptouch() {
        format!(
            "Print Preview ({} — Exact Printed Output)",
            app.jig_label.format_dims()
        )
    } else {
        "Print Preview (80x30mm — Exact Printed Output)".to_string()
    };
    egui::Window::new(modal_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);

            let zoom_choices: &[(f32, &str)] = if app.label_tab.is_ptouch() {
                &[(1.0_f32, "100%"), (1.5_f32, "150%"), (2.0_f32, "200%"), (2.5_f32, "250%")]
            } else {
                &[(1.0_f32, "100%"), (1.25_f32, "125%"), (1.5_f32, "150%")]
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Zoom:")
                        .size(13.5)
                        .strong()
                        .color(p.text_primary),
                );
                for &(val, label) in zoom_choices {
                    let sel = (app.print_preview_zoom - val).abs() < 0.05;
                    if ui.selectable_label(sel, label).clicked() {
                        app.print_preview_zoom = val;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let printer_hint = if app.label_tab.is_ptouch() {
                        app.printer_name_jig
                            .as_deref()
                            .unwrap_or("Not set (pick P-Touch Cube on Print)")
                    } else {
                        app.printer_name_return
                            .as_deref()
                            .unwrap_or("Default / pick on Print")
                    };
                    ui.label(
                        RichText::new(format!("Printer: {} • No outer border", printer_hint))
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                });
            });

            ui.add_space(8.0);

            let (base_w, base_h, max_zoom) = if app.label_tab.is_ptouch() {
                let (w, h) = fit_preview_size(
                    app.jig_label.clamped_length_mm(),
                    app.jig_label.clamped_tape_mm(),
                    280.0_f32,
                    180.0_f32,
                );
                (w, h, 2.5_f32)
            } else {
                (480.0_f32, 180.0_f32, 1.8_f32)
            };
            let zoom = app.print_preview_zoom.clamp(0.8, max_zoom);
            let label_w = base_w * zoom;
            let label_h = base_h * zoom;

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
                    // Pure white borderless sticker
                    painter.rect_filled(paper, 0.0, Color32::WHITE);

                    match app.label_tab {
                        LabelTab::ReturnLabel => {
                            draw_return_label_exact_preview(
                                &painter,
                                paper,
                                zoom,
                                &app.return_label,
                                &app.return_label_font,
                            );
                        }
                        LabelTab::JigLabel => {
                            draw_jig_label_exact_preview(&painter, paper, &app.jig_label);
                        }
                        LabelTab::PositionLabel => {
                            draw_position_label_exact_preview(
                                &painter,
                                paper,
                                &app.position_label,
                                &app.jig_label,
                            );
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
    ret_font: &ReturnLabelFontSettings,
) {
    let pad_x = (paper.width() * 2.0) / 80.0;
    let pad_top = (paper.height() * 1.2) / 30.0;
    let pad_bot = (paper.height() * 1.5) / 30.0;

    let left = paper.left() + pad_x;
    let right = paper.right() - pad_x;
    let top = paper.top() + pad_top;
    let bottom = paper.bottom() - pad_bot;
    let inner_w = right - left;
    let inner_h = bottom - top;

    let y0 = top;
    let y1 = top + inner_h * 0.23;
    let y2 = top + inner_h * 0.49;
    let y3 = top + inner_h * 0.76;
    let y4 = bottom;

    let line_px = ret_font.line_thickness.preview_px();
    let line_stroke = Stroke::new((line_px * zoom).max(1.0_f32), Color32::BLACK);
    let box_stroke = Stroke::new((line_px * 1.05 * zoom).max(1.1_f32), Color32::BLACK);
    let chk_stroke = Stroke::new((line_px * 1.45 * zoom).max(1.6_f32), Color32::BLACK);

    let fam = resolve_preview_egui_family(
        ret_font.font_family,
        ret_font.weight,
        ret_font.zebra_boost,
    );
    let f_scale = ret_font.size_scale.clamp(0.80, 1.30);

    // 1. Header
    let hdr_font = FontId::new((14.5 * f_scale).clamp(11.5, 18.0) * zoom, fam.clone());
    painter.text(
        egui::pos2((left + right) * 0.5, (y0 + y1) * 0.5),
        egui::Align2::CENTER_CENTER,
        ret.header.trim(),
        hdr_font,
        Color32::BLACK,
    );
    painter.line_segment([egui::pos2(left, y1), egui::pos2(right, y1)], line_stroke);

    // 2. Checkboxes Row
    let chk_font = FontId::new((11.2 * f_scale).clamp(9.2, 12.6) * zoom, fam.clone());
    let box_sz = ((paper.height() * 3.0) / 30.0).clamp(10.0, (y2 - y1) * 0.65);
    let lbl_gap = 3.5 * zoom;
    let mut item_widths = [0.0_f32; 7];
    let mut total_w = 0.0_f32;
    let mut galleys = Vec::with_capacity(7);
    for (i, &lbl) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
        let g = painter.layout_no_wrap(lbl.to_string(), chk_font.clone(), Color32::BLACK);
        item_widths[i] = g.size().x + lbl_gap + box_sz;
        total_w += item_widths[i];
        galleys.push(g);
    }
    let gap = ((inner_w - total_w) / 6.0).max(1.5);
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
    let r_font = FontId::new((12.5 * f_scale).clamp(10.0, 15.5) * zoom, fam.clone());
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
    let f_font = FontId::new((11.5 * f_scale).clamp(9.2, 13.8) * zoom, fam);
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

fn fit_preview_size(len_mm: f32, tape_mm: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    let scale = (max_w / len_mm.max(1.0)).min(max_h / tape_mm.max(1.0));
    ((len_mm * scale).max(120.0), (tape_mm * scale).max(60.0))
}

fn render_jig_label_preview_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        let dims_upper = app.jig_label.format_dims().to_ascii_uppercase();
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(
                ui::strong_text(format!("JIG LABEL PREVIEW ({} — HORIZONTAL)", dims_upper))
                    .size(13.5)
                    .color(p.text_secondary),
            );
            ui.label(
                RichText::new("QR code encodes the tool reference • Outer box border is not printed")
                    .size(13.0)
                    .color(p.text_secondary),
            );
            ui.add_space(18.0);
        });

        // Centered horizontal sticker preview matching configured Length × Tape aspect ratio
        let max_w = 490.0_f32.min((ui.available_width() - 32.0).max(320.0));
        let (label_w, label_h) = fit_preview_size(
            app.jig_label.clamped_length_mm(),
            app.jig_label.clamped_tape_mm(),
            max_w,
            260.0_f32,
        );
        let side_pad = ((ui.available_width() - label_w) * 0.5).max(0.0);

        ui.horizontal(|ui| {
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }
            let (paper, _) =
                ui.allocate_exact_size(egui::vec2(label_w, label_h), egui::Sense::hover());
            let painter = ui.painter_at(paper);
            painter.rect_filled(paper, 0.0, Color32::WHITE);
            draw_jig_label_exact_preview(&painter, paper, &app.jig_label);
            // Editor guide border only (never printed)
            painter.rect_stroke(
                paper,
                0.0,
                Stroke::new(1.5_f32, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
        });

        ui.add_space(18.0);
        render_ptouch_settings_subcard(app, ui, "jig");
    });
}

fn render_jig_label_controls_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);
    let mut print_now = false;

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.horizontal(|ui| {
            ui.label(
                ui::strong_text("JIG LABEL CONTENT")
                    .size(14.5)
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::compact_button(ui, "Reset").clicked() {
                    app.jig_label.code.clear();
                    app.jig_label.name.clear();
                }
            });
        });
        ui.add_space(6.0);

        ui.label(
            RichText::new("Tool / Jig Reference (printed & encoded in QR):")
                .size(13.0)
                .strong()
                .color(p.text_primary),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.jig_label.code)
                .hint_text("e.g. JC4081")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);

        ui.label(
            RichText::new("Tool / Jig Name (top line):")
                .size(13.0)
                .strong()
                .color(p.text_primary),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.jig_label.name)
                .hint_text("e.g. Spirale / Coil Pipe")
                .desired_width(ui.available_width()),
        );

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.label(
            ui::strong_text("SEARCH REFERENCE IN DATABASE")
                .size(13.5)
                .color(p.text_primary),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.jig_catalog_search)
                .hint_text("Search code or name (e.g. JA3943, JC4081)...")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);

        let q = app.jig_catalog_search.trim().to_ascii_lowercase();
        let matches: Vec<(String, String)> = app
            .all_tools
            .iter()
            .filter(|t| {
                q.is_empty()
                    || t.code.to_ascii_lowercase().contains(&q)
                    || t.name.to_ascii_lowercase().contains(&q)
            })
            .map(|t| (t.code.clone(), t.name.clone()))
            .collect();

        let list_h = (ui.available_height() - 16.0).max(150.0);
        if matches.is_empty() {
            ui.label(
                RichText::new("No matching tool references found in database.")
                    .size(13.0)
                    .color(p.text_secondary),
            );
        } else {
            egui::ScrollArea::vertical()
                .id_salt("jig_db_search_scroll")
                .max_height(list_h)
                .show(ui, |ui| {
                    for (code, name) in matches {
                        let is_selected = app.jig_label.code.trim().eq_ignore_ascii_case(&code);
                        ui::subcard_frame(ui, is_selected).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        ui::strong_text(&code)
                                            .size(13.5)
                                            .color(p.text_primary),
                                    );
                                    ui.label(
                                        RichText::new(&name)
                                            .size(12.5)
                                            .color(p.text_secondary),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui::primary_compact_button(ui, "Print").clicked() {
                                            app.jig_label.code = code.clone();
                                            app.jig_label.name = name.clone();
                                            print_now = true;
                                        }
                                        if ui::compact_button(ui, "Load").clicked() {
                                            app.jig_label.code = code.clone();
                                            app.jig_label.name = name.clone();
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
        }
    });

    if print_now {
        trigger_local_print(app);
    }
}

fn draw_jig_label_exact_preview(
    painter: &egui::Painter,
    paper: egui::Rect,
    jig: &crate::label_printer::JigLabelState,
) {
    let len_mm = jig.clamped_length_mm();
    let tape_mm = jig.clamped_tape_mm();
    let pad_x = (paper.width() * 1.6) / len_mm;
    let pad_top = (paper.height() * 1.0) / tape_mm;
    let pad_bot = (paper.height() * 1.2) / tape_mm;

    let left = paper.left() + pad_x;
    let right = paper.right() - pad_x;
    let top = paper.top() + pad_top;
    let bottom = paper.bottom() - pad_bot;
    let inner_w = (right - left).max(10.0);
    let inner_h = (bottom - top).max(10.0);

    let name_bottom = top + inner_h * 0.32;
    let bottom_top = name_bottom + (paper.height() * 0.6) / tape_mm;
    let bottom_h = (bottom - bottom_top).max(10.0);

    let fam = resolve_preview_egui_family(jig.font_family, jig.weight, true);
    let scale = jig.size_scale.clamp(0.80, 1.30);

    // 1. Top row: full-width Tool / Jig Name (auto-shrink to fit horizontally)
    let name_text = jig.name.trim();
    if !name_text.is_empty() {
        let max_px = (name_bottom - top + 2.0).max(9.0);
        let mut px = (paper.height() * 0.25 * scale).clamp(9.0, max_px);
        let galley = loop {
            let g = painter.layout_no_wrap(
                name_text.to_string(),
                FontId::new(px, fam.clone()),
                Color32::BLACK,
            );
            if g.size().x <= inner_w || px <= 8.0 {
                break g;
            }
            px -= 1.0;
        };
        let gx = left + (inner_w - galley.size().x).max(0.0) * 0.5;
        let gy = top + (name_bottom - top - galley.size().y) * 0.5;
        painter.galley(egui::pos2(gx, gy), galley, Color32::BLACK);
    }

    // 2. Bottom-left: crisp vector QR code encoding the tool reference
    let code_text = jig.code.trim();
    let mut code_left = left;
    if jig.show_qr && !code_text.is_empty() {
        if let Ok(qr) = crate::qr::encode_qr(code_text) {
            let qr_box = bottom_h.min(inner_w * 0.42).max(21.0);
            let module_sz = qr_box / qr.size as f32;
            let qr_draw_sz = module_sz * qr.size as f32;
            let qr_x = left;
            let qr_y = bottom_top + (bottom_h - qr_draw_sz) * 0.5;

            for my in 0..qr.size {
                for mx in 0..qr.size {
                    if qr.get(mx, my) {
                        let min = egui::pos2(
                            qr_x + mx as f32 * module_sz,
                            qr_y + my as f32 * module_sz,
                        );
                        let max = egui::pos2(
                            qr_x + (mx + 1) as f32 * module_sz,
                            qr_y + (my + 1) as f32 * module_sz,
                        );
                        painter.rect_filled(egui::Rect::from_min_max(min, max), 0.0, Color32::BLACK);
                    }
                }
            }
            code_left = qr_x + qr_draw_sz + (paper.width() * 1.5) / len_mm;
        }
    }

    // 3. Bottom-right: large bold Jig Code / Reference
    if !code_text.is_empty() {
        let avail_w = (right - code_left).max(10.0);
        let max_px = (bottom_h * 0.92).max(10.0);
        let mut px = (bottom_h * 0.70 * scale).clamp(10.0, max_px);
        let code_fam = if jig.weight == LabelFontWeight::Normal {
            ui::bold_family()
        } else {
            fam
        };
        let galley = loop {
            let g = painter.layout_no_wrap(
                code_text.to_string(),
                FontId::new(px, code_fam.clone()),
                Color32::BLACK,
            );
            if g.size().x <= avail_w || px <= 10.0 {
                break g;
            }
            px -= 1.0;
        };
        let gx = if jig.show_qr {
            code_left
        } else {
            left + (inner_w - galley.size().x).max(0.0) * 0.5
        };
        let gy = bottom_top + (bottom_h - galley.size().y) * 0.5;
        painter.galley(egui::pos2(gx, gy), galley, Color32::BLACK);
    }
}

fn render_ptouch_settings_subcard(app: &mut JigsToolsApp, ui: &mut egui::Ui, id_prefix: &str) {
    let p = ui::palette(ui);
    let mut settings_changed = false;
    let dims_upper = app.jig_label.format_dims().to_ascii_uppercase();
    ui::subcard_frame(ui, false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                ui::strong_text(format!("P-TOUCH CUBE ({}) SETTINGS", dims_upper))
                    .size(13.0)
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let printer_label = app
                    .printer_name_jig
                    .as_deref()
                    .unwrap_or("Not configured — pick in Settings or Print");
                ui.label(
                    RichText::new(format!("Printer: {}", printer_label))
                        .size(12.5)
                        .color(p.accent_text)
                        .strong(),
                );
            });
        });
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tape (H):").strong().color(p.text_primary));
            if ui
                .add(
                    egui::DragValue::new(&mut app.jig_label.tape_height_mm)
                        .range(MIN_PTOUCH_TAPE_MM..=MAX_PTOUCH_TAPE_MM)
                        .speed(0.5)
                        .suffix(" mm"),
                )
                .changed()
            {
                settings_changed = true;
            }
            ui.label(RichText::new("×").strong().color(p.text_secondary));
            ui.label(RichText::new("Length (L):").strong().color(p.text_primary));
            if ui
                .add(
                    egui::DragValue::new(&mut app.jig_label.label_length_mm)
                        .range(MIN_PTOUCH_LENGTH_MM..=MAX_PTOUCH_LENGTH_MM)
                        .speed(0.5)
                        .suffix(" mm"),
                )
                .changed()
            {
                settings_changed = true;
            }
            if !app.jig_label.is_default_dims()
                && ui::compact_button(ui, "Reset 18×35mm").clicked()
            {
                app.jig_label.reset_dimensions();
                settings_changed = true;
            }
            ui.label(
                RichText::new("(Shared by Jig & Position Labels)")
                    .size(12.0)
                    .color(p.text_secondary),
            );
        });
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Font:").strong().color(p.text_primary));
            egui::ComboBox::from_id_salt(format!("{}_font_family", id_prefix))
                .selected_text(app.jig_label.font_family.label())
                .width(175.0)
                .show_ui(ui, |ui| {
                    for ff in LabelFontFamily::ALL {
                        if ui
                            .selectable_value(&mut app.jig_label.font_family, *ff, ff.label())
                            .clicked()
                        {
                            settings_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Weight:").strong().color(p.text_primary));
            egui::ComboBox::from_id_salt(format!("{}_font_weight", id_prefix))
                .selected_text(app.jig_label.weight.label())
                .width(90.0)
                .show_ui(ui, |ui| {
                    for w in LabelFontWeight::ALL {
                        if ui
                            .selectable_value(&mut app.jig_label.weight, *w, w.label())
                            .clicked()
                        {
                            settings_changed = true;
                        }
                    }
                });

            let mut scale_pct = (app.jig_label.size_scale * 100.0).round() as i32;
            ui.label(RichText::new("Scale:").strong().color(p.text_primary));
            if ui
                .add(
                    egui::Slider::new(&mut scale_pct, 80..=130)
                        .suffix("%")
                        .step_by(5.0),
                )
                .changed()
            {
                app.jig_label.size_scale = (scale_pct as f32 / 100.0).clamp(0.80, 1.30);
                settings_changed = true;
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut app.jig_label.show_qr, "Show QR Code")
                .changed()
            {
                settings_changed = true;
            }
            ui.add_space(10.0);
            let rot_label = format!(
                "Rotate 90° on Print (vertical {}mm P-Touch Cube tape)",
                format_mm_value(app.jig_label.clamped_tape_mm())
            );
            if ui
                .checkbox(&mut app.jig_label.rotate_90, rot_label)
                .changed()
            {
                settings_changed = true;
            }
        });
    });

    if settings_changed {
        app.save_jig_label_settings();
    }
}

fn render_position_label_preview_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        let pos_code = app.position_label.formatted_position();
        let pos_desc = app.position_label.describe_position();
        let dims_upper = app.jig_label.format_dims().to_ascii_uppercase();

        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.label(
                ui::strong_text(format!("POSITION LABEL PREVIEW ({} — HORIZONTAL)", dims_upper))
                    .size(13.5)
                    .color(p.text_secondary),
            );
            ui.label(
                RichText::new(format!("{}  •  Outer border is not printed", pos_desc))
                    .size(12.5)
                    .color(p.text_secondary),
            );
            ui.add_space(18.0);
        });

        let max_w = 490.0_f32.min((ui.available_width() - 32.0).max(320.0));
        let (label_w, label_h) = fit_preview_size(
            app.jig_label.clamped_length_mm(),
            app.jig_label.clamped_tape_mm(),
            max_w,
            260.0_f32,
        );
        let side_pad = ((ui.available_width() - label_w) * 0.5).max(0.0);

        ui.horizontal(|ui| {
            if side_pad > 0.0 {
                ui.add_space(side_pad);
            }
            let (paper, _) =
                ui.allocate_exact_size(egui::vec2(label_w, label_h), egui::Sense::hover());
            let painter = ui.painter_at(paper);
            painter.rect_filled(paper, 0.0, Color32::WHITE);
            draw_position_label_exact_preview(&painter, paper, &app.position_label, &app.jig_label);
            painter.rect_stroke(
                paper,
                0.0,
                Stroke::new(1.5_f32, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
        });

        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            let qr_info = app.position_label.qr_payload();
            ui.label(
                RichText::new(format!(
                    "Coordinate: {}  |  QR Payload: {}",
                    if pos_code.is_empty() { "-" } else { &pos_code },
                    if qr_info.is_empty() { "-" } else { &qr_info }
                ))
                .size(12.5)
                .color(p.accent_text)
                .strong(),
            );
        });

        ui.add_space(12.0);
        render_ptouch_settings_subcard(app, ui, "pos");
    });
}

fn render_position_label_controls_card(app: &mut JigsToolsApp, ui: &mut egui::Ui, avail_h: f32) {
    let p = ui::palette(ui);
    let mut print_now = false;

    ui::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height((avail_h - 12.0).max(380.0));

        ui.horizontal(|ui| {
            ui.label(
                ui::strong_text("POSITION & TOOL CONTENT")
                    .size(14.5)
                    .color(p.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::compact_button(ui, "Clear Tool").clicked() {
                    app.position_label.code.clear();
                    app.position_label.name.clear();
                }
            });
        });
        ui.add_space(6.0);

        // Tier Toggle: Central (Loc-Drw-Col-Line) vs Workbench (WSBxxx-Drw)
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    app.position_label.tier == PositionTier::Central,
                    "Central (Loc-Drw-Col-Line)",
                )
                .clicked()
            {
                app.position_label.tier = PositionTier::Central;
                if let Some(cs) = app.central_storages.first() {
                    if app.position_label.location.to_ascii_uppercase().starts_with("WSB") {
                        app.position_label.location = cs.code.clone();
                    }
                }
            }
            if ui
                .selectable_label(
                    app.position_label.tier == PositionTier::Workbench,
                    "Workbench (WSBxxx-Drw)",
                )
                .clicked()
            {
                app.position_label.tier = PositionTier::Workbench;
                if let Some(wb) = app.workbenches.first() {
                    if !app.position_label.location.to_ascii_uppercase().starts_with("WSB") {
                        app.position_label.location = wb.code.clone();
                    }
                }
            }
        });
        ui.add_space(6.0);

        // Coordinate Inputs
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Location:").strong().color(p.text_primary));
            match app.position_label.tier {
                PositionTier::Central => {
                    egui::ComboBox::from_id_salt("pos_lbl_cs_pick")
                        .selected_text(if app.position_label.location.trim().is_empty() {
                            "Storage..."
                        } else {
                            app.position_label.location.trim()
                        })
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for cs in &app.central_storages {
                                ui.selectable_value(
                                    &mut app.position_label.location,
                                    cs.code.clone(),
                                    format!("{} - {}", cs.code, cs.name),
                                );
                            }
                        });
                }
                PositionTier::Workbench => {
                    egui::ComboBox::from_id_salt("pos_lbl_wb_pick")
                        .selected_text(if app.position_label.location.trim().is_empty() {
                            "Bench..."
                        } else {
                            app.position_label.location.trim()
                        })
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for wb in &app.workbenches {
                                ui.selectable_value(
                                    &mut app.position_label.location,
                                    wb.code.clone(),
                                    format!("{} - {}", wb.code, wb.name),
                                );
                            }
                        });
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut app.position_label.location)
                    .hint_text(if app.position_label.tier == PositionTier::Central {
                        "SCA050"
                    } else {
                        "WSB001"
                    })
                    .desired_width(72.0),
            );
            ui.label("Drw:");
            ui.add(egui::DragValue::new(&mut app.position_label.drawer).range(1..=99));
            if app.position_label.tier == PositionTier::Central {
                ui.label("Col:");
                ui.add(egui::DragValue::new(&mut app.position_label.column).range(1..=99));
                ui.label("Line:");
                ui.add(egui::DragValue::new(&mut app.position_label.line).range(1..=99));
            }
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("Tool Ref:").strong().color(p.text_primary));
            ui.add(
                egui::TextEdit::singleline(&mut app.position_label.code)
                    .hint_text("Optional (e.g. JC4081)")
                    .desired_width(140.0),
            );
            ui.label(RichText::new("QR:").strong().color(p.text_primary));
            egui::ComboBox::from_id_salt("pos_lbl_qr_mode")
                .selected_text(app.position_label.qr_mode.label())
                .width(135.0)
                .show_ui(ui, |ui| {
                    for &mode in PositionQrMode::ALL {
                        ui.selectable_value(&mut app.position_label.qr_mode, mode, mode.label());
                    }
                });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name:").strong().color(p.text_primary));
            ui.add(
                egui::TextEdit::singleline(&mut app.position_label.name)
                    .hint_text("Optional tool name on top row")
                    .desired_width(ui.available_width()),
            );
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        ui.label(
            ui::strong_text("SEARCH CENTRAL & WORKBENCH STOCK")
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.pos_catalog_search)
                .hint_text("Search code, name, SCA050, WSB001...")
                .desired_width(ui.available_width()),
        );
        ui.add_space(6.0);

        let q = app.pos_catalog_search.trim().to_ascii_lowercase();
        let mut entries: Vec<(PositionTier, String, String, String)> = Vec::new();
        for t in &app.all_tools {
            if q.is_empty()
                || t.code.to_ascii_lowercase().contains(&q)
                || t.name.to_ascii_lowercase().contains(&q)
                || t.central_location.to_ascii_lowercase().contains(&q)
            {
                entries.push((
                    PositionTier::Central,
                    t.code.clone(),
                    t.name.clone(),
                    t.central_location.clone(),
                ));
            }
        }
        for item in &app.workbench_stock {
            if q.is_empty()
                || item.tool_code.to_ascii_lowercase().contains(&q)
                || item.tool_name.to_ascii_lowercase().contains(&q)
                || item.workbench_code.to_ascii_lowercase().contains(&q)
                || item.position.to_ascii_lowercase().contains(&q)
            {
                let pos_or_wb = if item.position.trim().is_empty() {
                    item.workbench_code.clone()
                } else {
                    item.position.clone()
                };
                entries.push((
                    PositionTier::Workbench,
                    item.tool_code.clone(),
                    item.tool_name.clone(),
                    pos_or_wb,
                ));
            }
        }

        let list_h = (ui.available_height() - 12.0).max(120.0);
        if entries.is_empty() {
            ui.label(
                RichText::new("No matching tools or positions found.")
                    .size(13.0)
                    .color(p.text_secondary),
            );
        } else {
            egui::ScrollArea::vertical()
                .id_salt("pos_db_search_scroll")
                .max_height(list_h)
                .show(ui, |ui| {
                    for (tier, code, name, pos_raw) in entries {
                        let badge_lbl = if tier == PositionTier::Central {
                            "CENTRAL"
                        } else {
                            "BENCH"
                        };
                        ui::subcard_frame(ui, false).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            ui::strong_text(&code)
                                                .size(13.0)
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "[{}] {}",
                                                badge_lbl,
                                                if pos_raw.is_empty() { "-" } else { &pos_raw }
                                            ))
                                            .size(12.0)
                                            .color(p.accent_text)
                                            .strong(),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&name).size(12.0).color(p.text_secondary),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui::primary_compact_button(ui, "Print").clicked() {
                                            apply_position_entry(
                                                &mut app.position_label,
                                                tier,
                                                &code,
                                                &name,
                                                &pos_raw,
                                            );
                                            print_now = true;
                                        }
                                        if ui::compact_button(ui, "Load").clicked() {
                                            apply_position_entry(
                                                &mut app.position_label,
                                                tier,
                                                &code,
                                                &name,
                                                &pos_raw,
                                            );
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
        }
    });

    if print_now {
        trigger_local_print(app);
    }
}

fn apply_position_entry(
    state: &mut PositionLabelState,
    tier: PositionTier,
    code: &str,
    name: &str,
    pos_raw: &str,
) {
    state.tier = tier;
    state.code = code.to_string();
    state.name = name.to_string();
    match tier {
        PositionTier::Central => {
            if let Some(cp) = CentralPosition::parse(pos_raw) {
                state.location = cp.location;
                state.drawer = cp.drawer;
                state.column = cp.column;
                state.line = cp.line;
            }
        }
        PositionTier::Workbench => {
            if let Some(wp) = WorkbenchPosition::parse(pos_raw) {
                state.location = wp.location;
                state.drawer = wp.drawer;
            } else if !pos_raw.trim().is_empty() {
                state.location = pos_raw.trim().to_ascii_uppercase();
                state.drawer = 1;
            }
        }
    }
}

fn draw_position_label_exact_preview(
    painter: &egui::Painter,
    paper: egui::Rect,
    pos_lbl: &PositionLabelState,
    jig: &crate::label_printer::JigLabelState,
) {
    let len_mm = jig.clamped_length_mm();
    let tape_mm = jig.clamped_tape_mm();
    let pad_x = (paper.width() * 1.4) / len_mm;
    let pad_top = (paper.height() * 0.9) / tape_mm;
    let pad_bot = (paper.height() * 1.0) / tape_mm;

    let left = paper.left() + pad_x;
    let right = paper.right() - pad_x;
    let top = paper.top() + pad_top;
    let bottom = paper.bottom() - pad_bot;
    let inner_w = (right - left).max(10.0);
    let inner_h = (bottom - top).max(10.0);

    let name_bottom = top + inner_h * 0.30;
    let bottom_top = name_bottom + (paper.height() * 0.5) / tape_mm;
    let bottom_h = (bottom - bottom_top).max(10.0);

    let fam = resolve_preview_egui_family(jig.font_family, jig.weight, true);
    let scale = jig.size_scale.clamp(0.80, 1.30);

    // 1. Top row: Tool Name (or coordinate description when bin-only)
    let top_text = if !pos_lbl.name.trim().is_empty() {
        pos_lbl.name.trim().to_string()
    } else {
        pos_lbl.describe_position()
    };
    if !top_text.is_empty() {
        let max_px = (name_bottom - top + 2.0).max(8.5);
        let mut px = (paper.height() * 0.23 * scale).clamp(8.5, max_px);
        let galley = loop {
            let g = painter.layout_no_wrap(
                top_text.clone(),
                FontId::new(px, fam.clone()),
                Color32::BLACK,
            );
            if g.size().x <= inner_w || px <= 7.5 {
                break g;
            }
            px -= 1.0;
        };
        let gx = left + (inner_w - galley.size().x).max(0.0) * 0.5;
        let gy = top + (name_bottom - top - galley.size().y) * 0.5;
        painter.galley(egui::pos2(gx, gy), galley, Color32::BLACK);
    }

    // 2. Bottom-left: crisp vector QR code
    let qr_data = pos_lbl.qr_payload();
    let mut right_left = left;
    if jig.show_qr && !qr_data.is_empty() {
        if let Ok(qr) = crate::qr::encode_qr(&qr_data) {
            let qr_box = bottom_h.min(inner_w * 0.38).max(21.0);
            let module_sz = qr_box / qr.size as f32;
            let qr_draw_sz = module_sz * qr.size as f32;
            let qr_x = left;
            let qr_y = bottom_top + (bottom_h - qr_draw_sz) * 0.5;

            for my in 0..qr.size {
                for mx in 0..qr.size {
                    if qr.get(mx, my) {
                        let min = egui::pos2(
                            qr_x + mx as f32 * module_sz,
                            qr_y + my as f32 * module_sz,
                        );
                        let max = egui::pos2(
                            qr_x + (mx + 1) as f32 * module_sz,
                            qr_y + (my + 1) as f32 * module_sz,
                        );
                        painter.rect_filled(egui::Rect::from_min_max(min, max), 0.0, Color32::BLACK);
                    }
                }
            }
            right_left = qr_x + qr_draw_sz + (paper.width() * 1.2) / len_mm;
        }
    }

    // 3. Bottom-right: stacked bold Tool Reference + full Coordinate
    let code_text = pos_lbl.code.trim();
    let pos_text = pos_lbl.formatted_position();
    let avail_w = (right - right_left).max(10.0);
    let code_fam = if jig.weight == LabelFontWeight::Normal {
        ui::bold_family()
    } else {
        fam
    };

    if !code_text.is_empty() {
        let mid_y = bottom_top + bottom_h * 0.52;
        let max_cpx = (bottom_h * 0.56).max(9.0);
        let mut cpx = (bottom_h * 0.46 * scale).clamp(9.0, max_cpx);
        let c_galley = loop {
            let g = painter.layout_no_wrap(
                code_text.to_string(),
                FontId::new(cpx, code_fam.clone()),
                Color32::BLACK,
            );
            if g.size().x <= avail_w || cpx <= 8.0 {
                break g;
            }
            cpx -= 1.0;
        };
        let cx = if jig.show_qr {
            right_left
        } else {
            left + (inner_w - c_galley.size().x).max(0.0) * 0.5
        };
        let cy = bottom_top + (mid_y - bottom_top - c_galley.size().y) * 0.5;
        painter.galley(egui::pos2(cx, cy), c_galley, Color32::BLACK);

        if !pos_text.is_empty() {
            let max_ppx = (bottom_h * 0.42).max(8.0);
            let mut ppx = (bottom_h * 0.30 * scale).clamp(8.0, max_ppx);
            let p_galley = loop {
                let g = painter.layout_no_wrap(
                    pos_text.clone(),
                    FontId::new(ppx, code_fam.clone()),
                    Color32::BLACK,
                );
                if g.size().x <= avail_w || ppx <= 7.5 {
                    break g;
                }
                ppx -= 0.8;
            };
            let px = if jig.show_qr {
                right_left
            } else {
                left + (inner_w - p_galley.size().x).max(0.0) * 0.5
            };
            let py = mid_y + (bottom - mid_y - p_galley.size().y) * 0.5;
            painter.galley(egui::pos2(px, py), p_galley, Color32::BLACK);
        }
    } else if !pos_text.is_empty() {
        let max_ppx = (bottom_h * 0.65).max(9.0);
        let mut ppx = (bottom_h * 0.44 * scale).clamp(9.0, max_ppx);
        let p_galley = loop {
            let g = painter.layout_no_wrap(
                pos_text.clone(),
                FontId::new(ppx, code_fam.clone()),
                Color32::BLACK,
            );
            if g.size().x <= avail_w || ppx <= 9.0 {
                break g;
            }
            ppx -= 0.8;
        };
        let px = if jig.show_qr {
            right_left
        } else {
            left + (inner_w - p_galley.size().x).max(0.0) * 0.5
        };
        let py = bottom_top + (bottom_h - p_galley.size().y) * 0.5;
        painter.galley(egui::pos2(px, py), p_galley, Color32::BLACK);
    }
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
    let family = resolve_preview_egui_family(txt.font_family, txt.weight, txt.zebra_boost);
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
