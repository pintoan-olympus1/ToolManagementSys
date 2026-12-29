use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use crate::app::{ConfirmDelete, JigsToolsApp};
use crate::models::{
    contains_token_ci, format_cents, parse_comma_list, parse_dollars_to_cents, CentralPosition,
    RequestKind, RequestPriority, ToolCategory, ToolInput, WorkStandardFilter,
};
use crate::ui;

enum CatalogAction {
    ViewImages(usize),
    Edit(usize),
    MoveToBench(usize),
    Request(usize),
    Delete(i64, String),
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Tools & Jigs Catalog").color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui::primary_button(ui, "+ Add Tool / Jig").clicked() {
                app.open_new_tool_modal();
            }
            if ui::compact_button(ui, "+ New EXJIG")
                .on_hover_text("Add an unmarked jig with an auto-generated EXJIGxxx reference")
                .clicked()
            {
                app.open_new_exjig_modal();
            }
            if ui::compact_button(ui, "Import...").clicked() {
                app.open_import_modal();
            }
            let can_export = !app.filtered_tools.is_empty();
            if ui
                .add_enabled(
                    can_export,
                    egui::Button::new(
                        RichText::new("Export CSV...")
                            .size(13.5)
                            .strong()
                            .color(if can_export {
                                p.text_primary
                            } else {
                                p.text_secondary
                            }),
                    ),
                )
                .on_hover_text("Export the currently filtered tools to a CSV file")
                .clicked()
            {
                app.export_filtered_tools_csv();
            }
        });
    });
    ui.add_space(8.0);

    // Filter Bar (Model -> Work Standard -> Jig/Tool cascading filters + Search + Category + Low Stock)
    let mut filter_changed = false;
    ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Search:").strong().color(p.text_primary));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut app.catalog_filter.search)
                    .hint_text("Code, name, model, WS...")
                    .desired_width(190.0),
            );
            if resp.changed() {
                filter_changed = true;
            }

            ui.separator();
            ui.label(RichText::new("Model:").strong().color(p.text_primary));
            let all_models = collect_unique_sorted(app.all_tools.iter().flat_map(|t| t.models.iter()));
            let selected_model_label = app
                .catalog_filter
                .model
                .clone()
                .unwrap_or_else(|| "All Models".to_string());

            egui::ComboBox::from_id_salt("catalog_model_filter")
                .selected_text(selected_model_label)
                .width(175.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.catalog_filter.model, None, "All Models")
                        .clicked()
                    {
                        filter_changed = true;
                    }
                    for m in &all_models {
                        if ui
                            .selectable_value(&mut app.catalog_filter.model, Some(m.clone()), m)
                            .clicked()
                        {
                            // Clear selected WS if no tool for this model has that WS
                            if let Some(ws_code) = app.catalog_filter.work_standard.specific_code()
                            {
                                let ws_still_valid = app.all_tools.iter().any(|t| {
                                    contains_token_ci(&t.models, m)
                                        && contains_token_ci(&t.work_standards, ws_code)
                                });
                                if !ws_still_valid {
                                    app.catalog_filter.work_standard = WorkStandardFilter::All;
                                }
                            }
                            // Clear selected Jig/Tool if it does not belong to the newly chosen model
                            if let Some(tid) = app.catalog_filter.tool_id {
                                let matches_model = app
                                    .all_tools
                                    .iter()
                                    .find(|t| t.id == tid)
                                    .map(|t| contains_token_ci(&t.models, m))
                                    .unwrap_or(false);
                                if !matches_model {
                                    app.catalog_filter.tool_id = None;
                                }
                            }
                            filter_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Work Standard:").strong().color(p.text_primary));
            let allowed_ws = collect_unique_sorted(
                app.all_tools
                    .iter()
                    .filter(|t| match &app.catalog_filter.model {
                        Some(m) => contains_token_ci(&t.models, m),
                        None => true,
                    })
                    .flat_map(|t| t.work_standards.iter()),
            );

            let selected_ws_label = match &app.catalog_filter.work_standard {
                WorkStandardFilter::All => "All Standards".to_string(),
                WorkStandardFilter::Unassigned => "Unassigned (No WS)".to_string(),
                WorkStandardFilter::Specific(code) => code.clone(),
            };

            egui::ComboBox::from_id_salt("catalog_ws_filter")
                .selected_text(selected_ws_label)
                .width(185.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut app.catalog_filter.work_standard,
                            WorkStandardFilter::All,
                            "All Standards",
                        )
                        .clicked()
                    {
                        filter_changed = true;
                    }
                    if ui
                        .selectable_value(
                            &mut app.catalog_filter.work_standard,
                            WorkStandardFilter::Unassigned,
                            "Unassigned (No WS)",
                        )
                        .clicked()
                    {
                        if let Some(tid) = app.catalog_filter.tool_id {
                            let is_unassigned = app
                                .all_tools
                                .iter()
                                .find(|t| t.id == tid)
                                .map(|t| t.work_standards.is_empty())
                                .unwrap_or(false);
                            if !is_unassigned {
                                app.catalog_filter.tool_id = None;
                            }
                        }
                        filter_changed = true;
                    }
                    for ws in &allowed_ws {
                        if ui
                            .selectable_value(
                                &mut app.catalog_filter.work_standard,
                                WorkStandardFilter::Specific(ws.clone()),
                                ws,
                            )
                            .clicked()
                        {
                            if let Some(tid) = app.catalog_filter.tool_id {
                                let matches_ws = app
                                    .all_tools
                                    .iter()
                                    .find(|t| t.id == tid)
                                    .map(|t| contains_token_ci(&t.work_standards, ws))
                                    .unwrap_or(false);
                                if !matches_ws {
                                    app.catalog_filter.tool_id = None;
                                }
                            }
                            filter_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Jig / Tool:").strong().color(p.text_primary));
            let allowed_jigs: Vec<(i64, String)> = app
                .all_tools
                .iter()
                .filter(|t| {
                    if let Some(ref m) = app.catalog_filter.model {
                        if !contains_token_ci(&t.models, m) {
                            return false;
                        }
                    }
                    match &app.catalog_filter.work_standard {
                        WorkStandardFilter::All => true,
                        WorkStandardFilter::Unassigned => t.work_standards.is_empty(),
                        WorkStandardFilter::Specific(ws_code) => {
                            contains_token_ci(&t.work_standards, ws_code)
                        }
                    }
                })
                .map(|t| (t.id, format!("{} - {}", t.code, t.name)))
                .collect();

            let selected_jig_label = app
                .catalog_filter
                .tool_id
                .and_then(|id| app.all_tools.iter().find(|t| t.id == id))
                .map(|t| format!("{} - {}", t.code, t.name))
                .unwrap_or_else(|| "All Jigs / Tools".to_string());

            egui::ComboBox::from_id_salt("catalog_jig_filter")
                .selected_text(selected_jig_label)
                .width(195.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.catalog_filter.tool_id, None, "All Jigs / Tools")
                        .clicked()
                    {
                        filter_changed = true;
                    }
                    for (tid, label) in &allowed_jigs {
                        if ui
                            .selectable_value(
                                &mut app.catalog_filter.tool_id,
                                Some(*tid),
                                label,
                            )
                            .clicked()
                        {
                            filter_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Category:").strong().color(p.text_primary));
            let cat_label = app
                .catalog_filter
                .category
                .as_deref()
                .unwrap_or("All Categories");
            egui::ComboBox::from_id_salt("catalog_cat_filter")
                .selected_text(cat_label)
                .width(130.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.catalog_filter.category, None, "All Categories")
                        .clicked()
                    {
                        filter_changed = true;
                    }
                    for cat in ToolCategory::ALL {
                        let s = cat.as_str().to_string();
                        if ui
                            .selectable_value(
                                &mut app.catalog_filter.category,
                                Some(s.clone()),
                                cat.as_str(),
                            )
                            .clicked()
                        {
                            filter_changed = true;
                        }
                    }
                });

            if ui
                .checkbox(&mut app.catalog_filter.low_stock_only, "Low Stock Only")
                .changed()
            {
                filter_changed = true;
            }

            if ui::compact_button(ui, "Clear Filters").clicked() {
                app.catalog_filter = Default::default();
                filter_changed = true;
            }
        });
    });

    if filter_changed {
        app.reload_all();
    }

    ui.add_space(8.0);

    // Summary line
    let filtered_total_val: i64 = app
        .filtered_tools
        .iter()
        .map(|t| t.total_value_cents())
        .sum();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "Showing {} tool(s) • Filtered Total Inventory Value: {}",
                app.filtered_tools.len(),
                format_cents(filtered_total_val)
            ))
            .size(14.0)
            .strong()
            .color(p.text_secondary),
        );
    });
    ui.add_space(4.0);

    let mut action: Option<CatalogAction> = None;

    ui::card_frame(ui).show(ui, |ui| {
        if app.filtered_tools.is_empty() {
            ui.set_min_height(140.0);
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("No tools match your current filters.")
                        .color(p.text_secondary),
                );
            });
            return;
        }

        let avail_h = ui.available_height().max(260.0);
        ui.push_id("catalog_main_table", |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .max_scroll_height(avail_h)
                .column(Column::exact(54.0)) // Image
                .column(Column::exact(102.0)) // Code
                .column(Column::remainder().at_least(150.0)) // Name
                .column(Column::exact(92.0)) // Category
                .column(Column::exact(155.0)) // Models
                .column(Column::exact(140.0)) // Work Standards
                .column(Column::exact(145.0)) // Central Position
                .column(Column::exact(58.0)) // Bench
                .column(Column::exact(56.0)) // Total
                .column(Column::exact(88.0)) // Unit Cost
                .column(Column::exact(96.0)) // Total Cost
                .column(Column::exact(112.0)) // Status
                .column(Column::exact(228.0)) // Actions
                .header(34.0, |mut header| {
                    for h in [
                        "Img",
                        "Code",
                        "Name",
                        "Category",
                        "Models",
                        "Work Standards",
                        "Central (Position)",
                        "Bench",
                        "Total",
                        "Unit Cost",
                        "Total Value",
                        "Stock Alert",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(ui::strong_text(h).color(p.text_primary));
                        });
                    }
                })
                .body(|body| {
                    body.rows(56.0, app.filtered_tools.len(), |mut row| {
                        let idx = row.index();
                        let tool = &app.filtered_tools[idx];

                        let tool_id = tool.id;
                        let imgs = tool.image_paths.clone();
                        let code = tool.code.clone();
                        let name = tool.name.clone();
                        let cat = tool.category.as_str().to_string();
                        let model_codes = tool.models.clone();
                        let ws_tags = tool.work_standards.clone();
                        let central_qty = tool.central_qty;
                        let central_loc = tool.central_location.clone();
                        let wb_qty = tool.workbench_qty;
                        let total_qty = tool.total_qty();
                        let unit_cost = format_cents(tool.unit_cost_cents);
                        let total_val = format_cents(tool.total_value_cents());
                        let alert = tool.alert_level();

                        row.col(|ui| {
                            if app.images.show_thumbnail_gallery(ui, &imgs, 46.0) {
                                action = Some(CatalogAction::ViewImages(idx));
                            }
                        });
                        row.col(|ui| {
                            ui.label(ui::strong_text(&code).color(p.text_primary));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&name).color(p.text_primary));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&cat).color(p.text_secondary));
                        });
                        row.col(|ui| {
                            if model_codes.is_empty() {
                                ui.label(RichText::new("-").color(p.text_secondary));
                            } else {
                                let preview = if model_codes.len() <= 2 {
                                    model_codes.join(", ")
                                } else {
                                    format!(
                                        "{}, {} +{}",
                                        model_codes[0],
                                        model_codes[1],
                                        model_codes.len() - 2
                                    )
                                };
                                ui.label(
                                    RichText::new(preview)
                                        .size(13.0)
                                        .color(p.text_primary),
                                )
                                .on_hover_text(model_codes.join(", "));
                            }
                        });
                        row.col(|ui| {
                            if ws_tags.is_empty() {
                                ui.label(
                                    RichText::new("Unassigned")
                                        .size(13.0)
                                        .italics()
                                        .color(p.text_secondary),
                                );
                            } else {
                                let preview = if ws_tags.len() <= 2 {
                                    ws_tags.join(", ")
                                } else {
                                    format!(
                                        "{}, {} +{}",
                                        ws_tags[0],
                                        ws_tags[1],
                                        ws_tags.len() - 2
                                    )
                                };
                                ui.label(
                                    RichText::new(preview)
                                        .size(13.5)
                                        .strong()
                                        .color(p.accent_text),
                                )
                                .on_hover_text(ws_tags.join(", "));
                            }
                        });
                        row.col(|ui| {
                            let c_str = if central_loc.is_empty() {
                                format!("{}", central_qty)
                            } else {
                                format!("{} ({})", central_qty, central_loc)
                            };
                            let lbl = ui.label(RichText::new(c_str).color(p.text_primary));
                            if let Some(cp) = CentralPosition::parse(&central_loc) {
                                lbl.on_hover_text(cp.describe());
                            }
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(wb_qty.to_string()).color(p.text_primary));
                        });
                        row.col(|ui| {
                            ui.label(
                                ui::strong_text(total_qty.to_string())
                                    .color(p.text_primary),
                            );
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&unit_cost).color(p.text_primary));
                        });
                        row.col(|ui| {
                            ui.label(
                                ui::strong_text(&total_val).color(p.text_primary),
                            );
                        });
                        row.col(|ui| {
                            ui::alert_badge(ui, alert);
                        });
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                if ui::compact_button(ui, "Edit").clicked() {
                                    action = Some(CatalogAction::Edit(idx));
                                }
                                if ui::compact_button(ui, "Move").clicked() {
                                    action = Some(CatalogAction::MoveToBench(idx));
                                }
                                if ui::compact_button(ui, "Req").clicked() {
                                    action = Some(CatalogAction::Request(idx));
                                }
                                if ui::danger_compact_button(ui, "Del").clicked() {
                                    action = Some(CatalogAction::Delete(
                                        tool_id,
                                        format!("{} ({})", code, name),
                                    ));
                                }
                            });
                        });
                    });
                });
        });
    });

    if let Some(act) = action {
        match act {
            CatalogAction::ViewImages(idx) => {
                if let Some(t) = app.filtered_tools.get(idx).cloned() {
                    app.open_image_gallery(&t, 0);
                }
            }
            CatalogAction::Edit(idx) => {
                if let Some(t) = app.filtered_tools.get(idx).cloned() {
                    app.open_edit_tool_modal(&t);
                }
            }
            CatalogAction::MoveToBench(idx) => {
                if let Some(t) = app.filtered_tools.get(idx).cloned() {
                    app.jump_to_transfer_central_to_bench(&t);
                }
            }
            CatalogAction::Request(idx) => {
                if let Some(t) = app.filtered_tools.get(idx).cloned() {
                    app.open_request_modal(
                        RequestKind::InternalTransfer,
                        Some(&t),
                        None,
                        Some(1),
                        RequestPriority::Normal,
                    );
                }
            }
            CatalogAction::Delete(id, label) => {
                app.confirm_delete = Some(ConfirmDelete::Tool { id, label });
            }
        }
    }
}

pub fn render_tool_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.tool_modal.take() else {
        return;
    };

    let title = if modal.receive_request_id.is_some() {
        "Register New Tool & Receive into Central Storage"
    } else if modal.editing_id.is_some() {
        "Edit Tool / Jig"
    } else {
        "Add New Tool / Jig"
    };

    let mut keep_open = true;
    let mut save_clicked = false;
    let mut pick_images_clicked = false;
    let mut view_large_clicked = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(true)
        .default_width(780.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            ui.horizontal_top(|ui| {
                // Left column: Multi-image preview, reference filenames & gallery strip
                ui.vertical(|ui| {
                    ui.set_width(220.0);
                    if !modal.image_paths.is_empty()
                        && modal.selected_image_idx >= modal.image_paths.len()
                    {
                        modal.selected_image_idx = modal.image_paths.len() - 1;
                    }

                    let active_img = modal.image_paths.get(modal.selected_image_idx).cloned();
                    let thumb_resp = ui
                        .scope(|ui| {
                            app.images.show_thumbnail(ui, active_img.as_deref(), 165.0);
                        })
                        .response;
                    if active_img.is_some()
                        && thumb_resp
                            .interact(egui::Sense::click())
                            .on_hover_text("Click to view full size")
                            .clicked()
                    {
                        view_large_clicked = true;
                    }

                    if let Some(ref fname) = active_img {
                        let caption = if fname.starts_with("_staging_") {
                            let safe = crate::image_store::ImageStore::sanitize_reference_for_filename(
                                &modal.code,
                            );
                            if modal.code.trim().is_empty() {
                                "Will be named <CODE>_NN.png on save".to_string()
                            } else {
                                format!("Will rename to {}_NN.png on save", safe)
                            }
                        } else {
                            fname.clone()
                        };
                        ui.label(
                            RichText::new(caption)
                                .size(11.5)
                                .color(p.accent_text),
                        );
                    }

                    ui.add_space(6.0);
                    if ui.button("+ Add Image(s)...").clicked() {
                        pick_images_clicked = true;
                    }

                    if !modal.image_paths.is_empty() {
                        ui.add_space(4.0);
                        let sel = modal.selected_image_idx;
                        let count = modal.image_paths.len();
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled(sel > 0, egui::Button::new("<")).clicked() {
                                modal.image_paths.swap(sel, sel - 1);
                                modal.selected_image_idx = sel - 1;
                            }
                            if ui
                                .add_enabled(sel + 1 < count, egui::Button::new(">"))
                                .clicked()
                            {
                                modal.image_paths.swap(sel, sel + 1);
                                modal.selected_image_idx = sel + 1;
                            }
                            if sel > 0 && ui::compact_button(ui, "Set Main").clicked() {
                                let moved = modal.image_paths.remove(sel);
                                modal.image_paths.insert(0, moved);
                                modal.selected_image_idx = 0;
                            }
                            if ui::danger_compact_button(ui, "Remove").clicked() {
                                modal.image_paths.remove(sel);
                                if modal.selected_image_idx >= modal.image_paths.len()
                                    && modal.selected_image_idx > 0
                                {
                                    modal.selected_image_idx -= 1;
                                }
                            }
                        });

                        ui.add_space(6.0);
                        egui::ScrollArea::horizontal()
                            .id_salt("tool_modal_img_strip")
                            .max_width(220.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (idx, fname) in modal.image_paths.iter().enumerate() {
                                        let is_sel = idx == modal.selected_image_idx;
                                        let border = if is_sel { p.accent } else { p.border };
                                        let sw = if is_sel { 2.0_f32 } else { 1.0_f32 };
                                        let resp = egui::Frame::new()
                                            .stroke(egui::Stroke::new(sw, border))
                                            .corner_radius(4.0)
                                            .inner_margin(egui::Margin::same(2))
                                            .show(ui, |ui| {
                                                app.images.show_thumbnail(ui, Some(fname), 40.0);
                                            })
                                            .response
                                            .interact(egui::Sense::click());
                                        let tip = if idx == 0 {
                                            format!("#1 (Main) — {}", fname)
                                        } else {
                                            format!("#{} — {}", idx + 1, fname)
                                        };
                                        if resp.on_hover_text(tip).clicked() {
                                            modal.selected_image_idx = idx;
                                        }
                                    }
                                });
                            });
                    }
                });

                ui.add_space(14.0);

                // Right column: Fields
                ui.vertical(|ui| {
                    egui::Grid::new("tool_modal_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(if modal.editing_id.is_none() {
                                "Tool Code:"
                            } else {
                                "Tool Code *:"
                            });
                            ui.horizontal(|ui| {
                                let hint = if modal.editing_id.is_none() {
                                    "Blank -> auto EXJIGxxx"
                                } else {
                                    "e.g. JIG-ALN-190"
                                };
                                ui.add(
                                    egui::TextEdit::singleline(&mut modal.code)
                                        .hint_text(hint)
                                        .desired_width(168.0),
                                );
                                if ui::compact_button(ui, "Gen EXJIG")
                                    .on_hover_text("Generate next sequential EXJIGxxx reference")
                                    .clicked()
                                {
                                    modal.code = app.next_exjig_code();
                                }
                            });
                            ui.end_row();

                            ui.label("Tool Name *:");
                            ui.add(
                                egui::TextEdit::singleline(&mut modal.name)
                                    .hint_text("e.g. Optical Alignment Jig")
                                    .desired_width(250.0),
                            );
                            ui.end_row();

                            ui.label("Category:");
                            egui::ComboBox::from_id_salt("tool_modal_cat")
                                .selected_text(modal.category.as_str())
                                .width(250.0)
                                .show_ui(ui, |ui| {
                                    for cat in ToolCategory::ALL {
                                        ui.selectable_value(
                                            &mut modal.category,
                                            *cat,
                                            cat.as_str(),
                                        );
                                    }
                                });
                            ui.end_row();

                            ui.label("Work Standards:");
                            ui.add(
                                egui::TextEdit::singleline(&mut modal.work_standards_text)
                                    .hint_text("Comma-separated, e.g. AFP20001, AWA20002")
                                    .desired_width(250.0),
                            );
                            ui.end_row();

                            ui.label("Models:");
                            ui.add(
                                egui::TextEdit::singleline(&mut modal.models_text)
                                    .hint_text("Comma-separated, e.g. ENF-V2, BF-H190")
                                    .desired_width(250.0),
                            );
                            ui.end_row();

                            ui.label("Unit Cost ($):");
                            ui.add(
                                egui::TextEdit::singleline(&mut modal.unit_cost_str)
                                    .desired_width(130.0),
                            );
                            ui.end_row();

                            ui.label("Central Storage Qty:");
                            ui.add(
                                egui::DragValue::new(&mut modal.central_qty).range(0..=1_000_000),
                            );
                            ui.end_row();

                            ui.label("Central Position:");
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(
                                        &mut modal.use_structured_location,
                                        "Structured (Loc-Drw-Col-Line)",
                                    );
                                });
                                if modal.use_structured_location {
                                    ui.horizontal_wrapped(|ui| {
                                        egui::ComboBox::from_id_salt("tool_modal_cs_pick")
                                            .selected_text(if modal.loc_code.trim().is_empty() {
                                                "Storage..."
                                            } else {
                                                modal.loc_code.trim()
                                            })
                                            .width(92.0)
                                            .show_ui(ui, |ui| {
                                                for cs in &app.central_storages {
                                                    ui.selectable_value(
                                                        &mut modal.loc_code,
                                                        cs.code.clone(),
                                                        format!("{} - {}", cs.code, cs.name),
                                                    );
                                                }
                                            });
                                        ui.add(
                                            egui::TextEdit::singleline(&mut modal.loc_code)
                                                .hint_text("SCA050")
                                                .desired_width(68.0),
                                        );
                                        ui.label("Drw:");
                                        ui.add(
                                            egui::DragValue::new(&mut modal.loc_drawer)
                                                .range(1..=99),
                                        );
                                        ui.label("Col:");
                                        ui.add(
                                            egui::DragValue::new(&mut modal.loc_column)
                                                .range(1..=99),
                                        );
                                        ui.label("Line:");
                                        ui.add(
                                            egui::DragValue::new(&mut modal.loc_line)
                                                .range(1..=99),
                                        );
                                    });
                                    let cp = CentralPosition {
                                        location: modal.loc_code.clone(),
                                        drawer: modal.loc_drawer,
                                        column: modal.loc_column,
                                        line: modal.loc_line,
                                    };
                                    let code_str = cp.format_code();
                                    if !code_str.is_empty() {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  •  {}",
                                                code_str,
                                                cp.describe()
                                            ))
                                            .size(12.0)
                                            .color(p.accent_text)
                                            .strong(),
                                        );
                                    }
                                } else {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut modal.central_location)
                                            .hint_text("Optional custom text or leave blank")
                                            .desired_width(250.0),
                                    );
                                }
                            });
                            ui.end_row();

                            ui.label("Low-Stock Alert Qty:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut modal.min_central_qty)
                                        .range(0..=100_000),
                                );
                                ui.label(
                                    RichText::new("(alert when Central <= this)")
                                        .size(13.0)
                                        .color(p.text_secondary),
                                );
                            });
                            ui.end_row();
                        });

                    ui.add_space(6.0);
                    ui.label("Description / Notes:");
                    ui.add(
                        egui::TextEdit::multiline(&mut modal.description)
                            .desired_rows(2)
                            .desired_width(390.0),
                    );
                });
            });

            ui.add_space(10.0);
            if modal.editing_id.is_none() && app.enabled_modules.label_printer {
                ui.checkbox(
                    &mut modal.open_in_printer_after_save,
                    "Open in Label Printer (P-Touch) after creating",
                );
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                let btn_label = if modal.receive_request_id.is_some() {
                    "Create Tool & Receive into Central"
                } else if modal.editing_id.is_some() {
                    "Save Changes"
                } else {
                    "Create Tool"
                };

                if ui::primary_button(ui, btn_label).clicked() {
                    save_clicked = true;
                }

                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if view_large_clicked && !modal.image_paths.is_empty() {
        app.image_gallery_modal = Some(crate::app::ImageGalleryModalState {
            tool_code: if modal.code.trim().is_empty() {
                "Tool".to_string()
            } else {
                modal.code.trim().to_string()
            },
            tool_name: modal.name.trim().to_string(),
            images: modal.image_paths.clone(),
            current_idx: modal.selected_image_idx,
        });
    }

    if pick_images_clicked {
        match app
            .images
            .pick_and_import_images(&modal.code, &modal.image_paths)
        {
            Ok(added) if !added.is_empty() => {
                modal.selected_image_idx = modal.image_paths.len();
                modal.image_paths.extend(added);
            }
            Ok(_) => {}
            Err(e) => app.notify_err(e),
        }
    }

    if save_clicked {
        if modal.name.trim().is_empty() {
            app.notify_err("Tool Name is required.");
            app.tool_modal = Some(modal);
            return;
        }
        if modal.code.trim().is_empty() {
            if modal.editing_id.is_none() {
                // Assign EXJIGxxx before finalizing images so files get the EXJIGxxx prefix
                modal.code = app.next_exjig_code();
            } else {
                app.notify_err("Tool Code is required.");
                app.tool_modal = Some(modal);
                return;
            }
        }
        let unit_cost_cents = match parse_dollars_to_cents(&modal.unit_cost_str) {
            Ok(c) => c,
            Err(e) => {
                app.notify_err(e);
                app.tool_modal = Some(modal);
                return;
            }
        };

        let finalized_images = match app.images.finalize_tool_images(
            &modal.code,
            &modal.image_paths,
            &modal.original_image_paths,
        ) {
            Ok(list) => list,
            Err(e) => {
                app.notify_err(e);
                app.tool_modal = Some(modal);
                return;
            }
        };

        let work_standards = parse_comma_list(&modal.work_standards_text);
        let models = parse_comma_list(&modal.models_text);

        let resolved_central_location = if modal.use_structured_location {
            let loc = modal.loc_code.trim().to_ascii_uppercase();
            if loc.is_empty() {
                String::new()
            } else {
                let _ = app.db.ensure_central_storage_exists(&loc);
                CentralPosition {
                    location: loc,
                    drawer: modal.loc_drawer,
                    column: modal.loc_column,
                    line: modal.loc_line,
                }
                .format_code()
            }
        } else {
            modal.central_location.trim().to_string()
        };

        let input = ToolInput {
            id: modal.editing_id,
            code: modal.code.clone(),
            name: modal.name.clone(),
            category: modal.category,
            description: modal.description.clone(),
            image_path: finalized_images.first().cloned(),
            image_paths: finalized_images.clone(),
            unit_cost_cents,
            central_qty: modal.central_qty,
            central_location: resolved_central_location,
            min_central_qty: modal.min_central_qty,
            work_standards,
            models,
        };

        let res = if let Some(req_id) = modal.receive_request_id {
            app.db
                .receive_purchase_request_new_tool(req_id, &input, &modal.receive_notes)
                .map(|_| {
                    format!(
                        "New tool '{}' registered and received into Central Storage.",
                        input.code
                    )
                })
        } else {
            let verb = if modal.editing_id.is_some() {
                "updated"
            } else {
                "created"
            };
            app.db
                .save_tool(&input)
                .map(|_| format!("Tool '{}' {}.", input.code, verb))
        };

        match res {
            Ok(msg) => {
                app.notify_ok(msg);
                app.reload_all();
                if modal.editing_id.is_none() && modal.open_in_printer_after_save {
                    app.jump_to_label_for_tool(&input.code, &input.name, &input.central_location);
                }
            }
            Err(e) => {
                modal.image_paths = finalized_images.clone();
                modal.original_image_paths = finalized_images;
                app.notify_err(e);
                app.tool_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.tool_modal = Some(modal);
    } else {
        // Non-destructive Cancel: delete only newly imported files that weren't previously saved
        let unsaved: Vec<String> = modal
            .image_paths
            .iter()
            .filter(|img| !modal.original_image_paths.contains(*img))
            .cloned()
            .collect();
        if !unsaved.is_empty() {
            app.images.delete_images(&unsaved);
        }
    }
}

pub fn render_import_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.import_modal.take() else {
        return;
    };

    let mut keep_open = true;
    let mut browse_clicked = false;
    let mut load_default_clicked = false;
    let mut import_clicked = false;
    let mut reload_preview_path: Option<std::path::PathBuf> = None;
    let default_path = app.find_default_tooltable_xlsx();

    egui::Window::new("Import Tools (.xlsx / .csv)")
        .collapsible(false)
        .resizable(true)
        .default_width(820.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);

            ui.horizontal_wrapped(|ui| {
                if ui::primary_button(ui, "Browse File (.xlsx / .csv)...").clicked() {
                    browse_clicked = true;
                }
                if default_path.is_some()
                    && ui::compact_button(ui, "Load tooltable\\tooltable.xlsx").clicked()
                {
                    load_default_clicked = true;
                }
                if let Some(ref fp) = modal.file_path {
                    ui.label(
                        RichText::new(fp.display().to_string())
                            .size(13.0)
                            .color(p.text_secondary),
                    );
                }
            });

            ui.add_space(8.0);

            if let Some(ref err) = modal.error {
                ui.label(RichText::new(err).color(p.danger).strong());
            }

            if let Some(ref parsed) = modal.parsed {
                let existing_codes: std::collections::HashSet<String> = app
                    .all_tools
                    .iter()
                    .map(|t| t.code.trim().to_ascii_uppercase())
                    .collect();
                let new_count = parsed
                    .rows
                    .iter()
                    .filter(|r| !existing_codes.contains(&r.code.trim().to_ascii_uppercase()))
                    .count();
                let update_count = parsed.rows.len() - new_count;

                let mut unique_models = std::collections::HashSet::new();
                let mut unique_ws = std::collections::HashSet::new();
                for r in &parsed.rows {
                    for m in &r.models {
                        unique_models.insert(m.to_ascii_uppercase());
                    }
                    for w in &r.work_standards {
                        unique_ws.insert(w.to_ascii_uppercase());
                    }
                }

                ui::highlight_frame(p.accent, p.bg_selected).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            ui::strong_text(format!("Sheet: {}", parsed.sheet_name))
                                .color(p.text_primary),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Tools: {} ({} new, {} update)",
                                parsed.rows.len(),
                                new_count,
                                update_count
                            ))
                            .strong()
                            .color(p.text_primary),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Models: {}", unique_models.len()))
                                .color(p.accent_text)
                                .strong(),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Work Standards: {}", unique_ws.len()))
                                .color(p.accent_text)
                                .strong(),
                        );
                    });
                    ui.label(
                        RichText::new(
                            "Existing tools keep their current stock quantities, bins, unit costs, and images; metadata and comma-separated Models/WS are merged.",
                        )
                        .size(12.5)
                        .color(p.text_secondary),
                    );
                });

                if !parsed.warnings.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Warnings ({}): {}",
                            parsed.warnings.len(),
                            parsed.warnings.join(" | ")
                        ))
                        .size(12.5)
                        .color(p.warning),
                    );
                }

                ui.add_space(8.0);

                ui.push_id("import_preview_table", |ui| {
                    TableBuilder::new(ui)
                        .striped(true)
                        .max_scroll_height(260.0)
                        .column(Column::exact(88.0))
                        .column(Column::exact(100.0))
                        .column(Column::exact(175.0))
                        .column(Column::remainder().at_least(180.0))
                        .header(28.0, |mut header| {
                            for h in ["Reference", "Work Std", "Models", "Tool Name"] {
                                header.col(|ui| {
                                    ui.label(ui::strong_text(h).color(p.text_primary));
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(28.0, parsed.rows.len(), |mut row| {
                                let item = &parsed.rows[row.index()];
                                row.col(|ui| {
                                    ui.label(ui::strong_text(&item.code).color(p.text_primary));
                                });
                                row.col(|ui| {
                                    if item.work_standards.is_empty() {
                                        ui.label(
                                            RichText::new("Unassigned")
                                                .italics()
                                                .color(p.text_secondary),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(item.work_standards.join(", "))
                                                .color(p.accent_text)
                                                .strong(),
                                        );
                                    }
                                });
                                row.col(|ui| {
                                    let preview = if item.models.len() <= 2 {
                                        item.models.join(", ")
                                    } else {
                                        format!(
                                            "{}, {} +{}",
                                            item.models[0],
                                            item.models[1],
                                            item.models.len() - 2
                                        )
                                    };
                                    ui.label(RichText::new(preview).color(p.text_primary))
                                        .on_hover_text(item.models.join(", "));
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(&item.name).color(p.text_primary));
                                });
                            });
                        });
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        &mut modal.auto_link_images,
                        "Auto-link matching images from Tool Images folder after import",
                    );
                    if ui
                        .checkbox(
                            &mut modal.auto_generate_exjig,
                            "Auto-generate EXJIGxxx for rows without Reference",
                        )
                        .changed()
                    {
                        reload_preview_path = modal.file_path.clone();
                    }
                });
            } else if modal.error.is_none() {
                ui.label(
                    RichText::new("Select an Excel (.xlsx) file such as tooltable.xlsx to preview and import tools.")
                        .color(p.text_secondary),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let row_count = modal.parsed.as_ref().map(|p| p.rows.len()).unwrap_or(0);
                let btn_text = if row_count > 0 {
                    format!("Import {} Tool(s)", row_count)
                } else {
                    "Import Tools".to_string()
                };
                if ui
                    .add_enabled(row_count > 0, egui::Button::new(ui::strong_text(btn_text)))
                    .clicked()
                {
                    import_clicked = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if browse_clicked {
        if let Some(picked) = rfd::FileDialog::new()
            .set_title("Select Tool List File (.xlsx or .csv)")
            .add_filter("Excel / CSV Tool List", &["xlsx", "csv"])
            .add_filter("Excel Workbook", &["xlsx"])
            .add_filter("CSV (Comma delimited)", &["csv"])
            .pick_file()
        {
            app.import_modal = Some(modal);
            app.load_import_preview(picked);
            return;
        }
    } else if load_default_clicked {
        if let Some(dp) = default_path {
            app.import_modal = Some(modal);
            app.load_import_preview(dp);
            return;
        }
    } else if let Some(fp) = reload_preview_path {
        app.import_modal = Some(modal);
        app.load_import_preview(fp);
        return;
    }

    if import_clicked {
        if let Some(ref parsed) = modal.parsed {
            app.execute_import(parsed, modal.auto_link_images);
        }
    } else if keep_open {
        app.import_modal = Some(modal);
    }
}

fn collect_unique_sorted<'a>(iter: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in iter {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_string());
        }
    }
    out.sort_by_key(|s| s.to_ascii_lowercase());
    out
}
