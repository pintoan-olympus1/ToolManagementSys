use std::collections::BTreeMap;

use eframe::egui::{self, RichText};

use crate::app::{
    AppTab, ConfirmDelete, JigsToolsApp, ModelModalState, WorkStandardModalState,
};
use crate::models::{format_cents, ProductModel, WorkStandard, WorkStandardFilter};
use crate::ui;

enum StandardsAction {
    NewModel,
    EditModel(ProductModel),
    DeleteModel(i64, String),
    FilterCatalogByModel(i64),
    NewWorkStandard,
    EditWorkStandard(WorkStandard),
    DeleteWorkStandard(i64, String),
    SelectWorkStandard(i64),
    FilterCatalogByWs(i64),
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Product Models & Work Standards").color(p.text_primary));
        ui.label(
            RichText::new("Link Work Standards (1, 2, 3...) to Product Models and Tools")
                .size(14.0)
                .color(p.text_secondary),
        );
    });
    ui.add_space(8.0);

    let mut action: Option<StandardsAction> = None;
    let avail_h = ui.available_height().max(300.0);

    ui.columns(2, |cols| {
        // Left Column: Product Models
        ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
            ui.set_min_height(avail_h - 32.0);
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("Product Models")
                        .size(17.0)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::primary_button(ui, "+ New Model").clicked() {
                        action = Some(StandardsAction::NewModel);
                    }
                });
            });
            ui.add_space(8.0);

            if app.models.is_empty() {
                ui.label(
                    RichText::new("No models configured yet. Create a model (e.g. MDL-190) and link Work Standards to it.")
                        .color(p.text_secondary),
                );
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("models_list_scroll")
                    .max_height((avail_h - 95.0).max(180.0))
                    .show(ui, |ui| {
                        for m in &app.models {
                            let ws_codes: Vec<String> = app
                                .work_standards
                                .iter()
                                .filter(|ws| m.work_standard_ids.contains(&ws.id))
                                .map(|ws| ws.code.clone())
                                .collect();

                            ui::subcard_frame(ui, false).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui::code_badge(ui, &m.code);
                                    ui.label(
                                        RichText::new(&m.name)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui::danger_compact_button(ui, "Del").clicked() {
                                                action = Some(StandardsAction::DeleteModel(
                                                    m.id,
                                                    format!("{} ({})", m.code, m.name),
                                                ));
                                            }
                                            if ui::compact_button(ui, "Edit").clicked() {
                                                action =
                                                    Some(StandardsAction::EditModel(m.clone()));
                                            }
                                            if ui::compact_button(ui, "View Tools").clicked() {
                                                action = Some(
                                                    StandardsAction::FilterCatalogByModel(m.id),
                                                );
                                            }
                                        },
                                    );
                                });
                                if !m.description.is_empty() {
                                    ui.label(
                                        RichText::new(&m.description)
                                            .size(13.5)
                                            .color(p.text_secondary),
                                    );
                                }
                                ui.add_space(2.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("Standards:")
                                            .size(13.5)
                                            .strong()
                                            .color(p.text_secondary),
                                    );
                                    if ws_codes.is_empty() {
                                        ui.label(
                                            RichText::new("None linked")
                                                .size(13.5)
                                                .color(p.text_secondary),
                                        );
                                    } else {
                                        for code in &ws_codes {
                                            ui::neutral_badge(ui, code);
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });
            }
        });

        // Right Column: Work Standards + Linked Tools Inspector
        ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
            ui.set_min_height(avail_h - 32.0);
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("Work Standards")
                        .size(17.0)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::primary_button(ui, "+ New Standard").clicked() {
                        action = Some(StandardsAction::NewWorkStandard);
                    }
                });
            });
            ui.add_space(8.0);

            if app.work_standards.is_empty() {
                ui.label(
                    RichText::new("No Work Standards yet. Create WS-001, WS-002, etc.")
                        .color(p.text_secondary),
                );
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("ws_list_scroll")
                    .max_height(((avail_h - 145.0) * 0.56).max(150.0))
                    .show(ui, |ui| {
                        for ws in &app.work_standards {
                            let is_selected = app.selected_ws_id == Some(ws.id);

                            let tool_count = app
                                .all_tools
                                .iter()
                                .filter(|t| {
                                    t.work_standards
                                        .iter()
                                        .any(|l| l.work_standard_id == ws.id)
                                })
                                .count();

                            let model_codes: Vec<String> = app
                                .models
                                .iter()
                                .filter(|m| ws.model_ids.contains(&m.id))
                                .map(|m| m.code.clone())
                                .collect();

                            ui::subcard_frame(ui, is_selected).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(
                                            is_selected,
                                            RichText::new(format!("{} — {}", ws.code, ws.title))
                                                .strong()
                                                .color(p.text_primary),
                                        )
                                        .clicked()
                                    {
                                        action = Some(StandardsAction::SelectWorkStandard(ws.id));
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui::danger_compact_button(ui, "Del").clicked() {
                                                action =
                                                    Some(StandardsAction::DeleteWorkStandard(
                                                        ws.id,
                                                        format!("{} ({})", ws.code, ws.title),
                                                    ));
                                            }
                                            if ui::compact_button(ui, "Edit").clicked() {
                                                action = Some(StandardsAction::EditWorkStandard(
                                                    ws.clone(),
                                                ));
                                            }
                                        },
                                    );
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} tool(s)", tool_count))
                                            .size(13.5)
                                            .strong()
                                            .color(p.accent_text),
                                    );
                                    if !model_codes.is_empty() {
                                        ui.label(
                                            RichText::new(format!(
                                                "• Models: {}",
                                                model_codes.join(", ")
                                            ))
                                            .size(13.5)
                                            .color(p.text_secondary),
                                        );
                                    }
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                // Selected Work Standard Tool Kit Inspector
                if let Some(ws_id) = app.selected_ws_id {
                    if let Some(ws) = app.work_standards.iter().find(|w| w.id == ws_id) {
                        let tools_in_ws: Vec<_> = app
                            .all_tools
                            .iter()
                            .filter(|t| {
                                t.work_standards
                                    .iter()
                                    .any(|l| l.work_standard_id == ws_id)
                            })
                            .collect();

                        let kit_cost: i64 = tools_in_ws
                            .iter()
                            .map(|t| {
                                t.unit_cost_cents * t.required_qty_for_ws(ws_id).unwrap_or(1)
                            })
                            .sum();

                        ui.horizontal(|ui| {
                            ui.label(
                                ui::strong_text(format!(
                                    "Tools Used in {} ({})",
                                    ws.code,
                                    tools_in_ws.len()
                                ))
                                .size(15.5)
                                .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(format!("Kit Cost: {}", format_cents(kit_cost)))
                                    .color(p.success)
                                    .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui::compact_button(ui, "Open in Catalog Filter ->").clicked()
                                    {
                                        action = Some(StandardsAction::FilterCatalogByWs(ws_id));
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);

                        egui::ScrollArea::vertical()
                            .id_salt("ws_tools_preview_scroll")
                            .max_height(((avail_h - 145.0) * 0.35).max(100.0))
                            .show(ui, |ui| {
                                if tools_in_ws.is_empty() {
                                    ui.label(
                                        RichText::new("No tools assigned to this Work Standard yet. Click 'Edit' above to link tools.")
                                            .size(13.5)
                                            .color(p.text_secondary),
                                    );
                                } else {
                                    for t in tools_in_ws {
                                        let req = t.required_qty_for_ws(ws_id).unwrap_or(1);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&t.code)
                                                    .strong()
                                                    .color(p.text_primary),
                                            );
                                            ui.label(
                                                RichText::new(&t.name).color(p.text_primary),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Req: {} | Central: {} | Bench: {}",
                                                            req, t.central_qty, t.workbench_qty
                                                        ))
                                                        .size(13.5)
                                                        .color(p.text_secondary),
                                                    );
                                                },
                                            );
                                        });
                                        ui.separator();
                                    }
                                }
                            });
                    }
                }
            }
        });
    });

    if let Some(act) = action {
        match act {
            StandardsAction::NewModel => {
                let mut ws_selected = BTreeMap::new();
                for ws in &app.work_standards {
                    ws_selected.insert(ws.id, false);
                }
                app.model_modal = Some(ModelModalState {
                    editing_id: None,
                    code: String::new(),
                    name: String::new(),
                    description: String::new(),
                    ws_selected,
                });
            }
            StandardsAction::EditModel(m) => {
                let mut ws_selected = BTreeMap::new();
                for ws in &app.work_standards {
                    ws_selected.insert(ws.id, m.work_standard_ids.contains(&ws.id));
                }
                app.model_modal = Some(ModelModalState {
                    editing_id: Some(m.id),
                    code: m.code,
                    name: m.name,
                    description: m.description,
                    ws_selected,
                });
            }
            StandardsAction::DeleteModel(id, label) => {
                app.confirm_delete = Some(ConfirmDelete::Model { id, label });
            }
            StandardsAction::FilterCatalogByModel(model_id) => {
                app.catalog_filter = Default::default();
                app.catalog_filter.model_id = Some(model_id);
                app.active_tab = AppTab::Catalog;
                app.reload_all();
            }
            StandardsAction::NewWorkStandard => {
                let mut model_selected = BTreeMap::new();
                for m in &app.models {
                    model_selected.insert(m.id, false);
                }
                let mut tool_assignments = BTreeMap::new();
                for t in &app.all_tools {
                    tool_assignments.insert(t.id, (false, 1));
                }
                app.ws_modal = Some(WorkStandardModalState {
                    editing_id: None,
                    code: String::new(),
                    title: String::new(),
                    description: String::new(),
                    model_selected,
                    tool_assignments,
                    tool_search: String::new(),
                });
            }
            StandardsAction::EditWorkStandard(ws) => {
                let mut model_selected = BTreeMap::new();
                for m in &app.models {
                    model_selected.insert(m.id, ws.model_ids.contains(&m.id));
                }
                let mut tool_assignments = BTreeMap::new();
                for t in &app.all_tools {
                    if let Some(link) = t
                        .work_standards
                        .iter()
                        .find(|l| l.work_standard_id == ws.id)
                    {
                        tool_assignments.insert(t.id, (true, link.required_qty));
                    } else {
                        tool_assignments.insert(t.id, (false, 1));
                    }
                }
                app.ws_modal = Some(WorkStandardModalState {
                    editing_id: Some(ws.id),
                    code: ws.code,
                    title: ws.title,
                    description: ws.description,
                    model_selected,
                    tool_assignments,
                    tool_search: String::new(),
                });
            }
            StandardsAction::DeleteWorkStandard(id, label) => {
                app.confirm_delete = Some(ConfirmDelete::WorkStandard { id, label });
            }
            StandardsAction::SelectWorkStandard(ws_id) => {
                app.selected_ws_id = Some(ws_id);
            }
            StandardsAction::FilterCatalogByWs(ws_id) => {
                app.catalog_filter = Default::default();
                app.catalog_filter.work_standard = WorkStandardFilter::Specific(ws_id);
                app.active_tab = AppTab::Catalog;
                app.reload_all();
            }
        }
    }

    render_model_modal(app, ui.ctx());
    render_ws_modal(app, ui.ctx());
}

fn render_model_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.model_modal.take() else {
        return;
    };

    let title = if modal.editing_id.is_some() {
        "Edit Product Model"
    } else {
        "New Product Model"
    };
    let mut keep_open = true;
    let mut save = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            ui.set_min_width(440.0);
            egui::Grid::new("model_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Model Code *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.code)
                            .hint_text("e.g. MDL-190")
                            .desired_width(250.0),
                    );
                    ui.end_row();

                    ui.label("Model Name *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.name)
                            .hint_text("e.g. Endoscope Series 190")
                            .desired_width(250.0),
                    );
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.label("Description:");
            ui.add(
                egui::TextEdit::multiline(&mut modal.description)
                    .desired_rows(2)
                    .desired_width(410.0),
            );

            ui.add_space(8.0);
            ui.label(
                RichText::new("Linked Work Standards:")
                    .strong()
                    .color(p.text_primary),
            );
            egui::ScrollArea::vertical()
                .id_salt("model_modal_ws_scroll")
                .max_height(155.0)
                .show(ui, |ui| {
                    if app.work_standards.is_empty() {
                        ui.label(
                            RichText::new("No Work Standards defined yet.")
                                .size(13.5)
                                .color(p.text_secondary),
                        );
                    } else {
                        for ws in &app.work_standards {
                            let checked = modal.ws_selected.entry(ws.id).or_insert(false);
                            ui.checkbox(checked, format!("{} — {}", ws.code, ws.title));
                        }
                    }
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Save Model").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if save {
        let ws_ids: Vec<i64> = modal
            .ws_selected
            .iter()
            .filter_map(|(&id, &sel)| if sel { Some(id) } else { None })
            .collect();
        match app.db.save_model(
            modal.editing_id,
            &modal.code,
            &modal.name,
            &modal.description,
            &ws_ids,
        ) {
            Ok(_) => {
                app.notify_ok(format!("Model '{}' saved.", modal.code.trim()));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.model_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.model_modal = Some(modal);
    }
}

fn render_ws_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.ws_modal.take() else {
        return;
    };

    let title = if modal.editing_id.is_some() {
        "Edit Work Standard"
    } else {
        "New Work Standard"
    };
    let mut keep_open = true;
    let mut save = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(true)
        .default_width(570.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            egui::Grid::new("ws_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Standard Code *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.code)
                            .hint_text("e.g. WS-001")
                            .desired_width(250.0),
                    );
                    ui.end_row();

                    ui.label("Title *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.title)
                            .hint_text("e.g. Lens Alignment SOP")
                            .desired_width(340.0),
                    );
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.label("Reference Notes / Description:");
            ui.add(
                egui::TextEdit::multiline(&mut modal.description)
                    .desired_rows(2)
                    .desired_width(530.0),
            );

            ui.add_space(8.0);
            ui.label(
                RichText::new("Used by Product Models:")
                    .strong()
                    .color(p.text_primary),
            );
            ui.horizontal_wrapped(|ui| {
                if app.models.is_empty() {
                    ui.label(
                        RichText::new("No models created yet.")
                            .size(13.5)
                            .color(p.text_secondary),
                    );
                } else {
                    for m in &app.models {
                        let checked = modal.model_selected.entry(m.id).or_insert(false);
                        ui.checkbox(checked, format!("{} ({})", m.code, m.name));
                    }
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Assigned Tools & Required Qty:")
                        .strong()
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.tool_search)
                            .hint_text("Filter tools...")
                            .desired_width(180.0),
                    );
                });
            });

            let filter_lower = modal.tool_search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("ws_modal_tools_scroll")
                .max_height(175.0)
                .show(ui, |ui| {
                    if app.all_tools.is_empty() {
                        ui.label(
                            RichText::new("No tools in catalog yet.")
                                .size(13.5)
                                .color(p.text_secondary),
                        );
                    } else {
                        for t in &app.all_tools {
                            if !filter_lower.is_empty()
                                && !t.code.to_lowercase().contains(&filter_lower)
                                && !t.name.to_lowercase().contains(&filter_lower)
                            {
                                continue;
                            }
                            let entry = modal.tool_assignments.entry(t.id).or_insert((false, 1));
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut entry.0, format!("{} — {}", t.code, t.name));
                                if entry.0 {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::DragValue::new(&mut entry.1).range(1..=999),
                                            );
                                            ui.label("Req Qty:");
                                        },
                                    );
                                }
                            });
                        }
                    }
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Save Standard").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if save {
        let model_ids: Vec<i64> = modal
            .model_selected
            .iter()
            .filter_map(|(&id, &sel)| if sel { Some(id) } else { None })
            .collect();
        let tool_links: Vec<(i64, i64)> = modal
            .tool_assignments
            .iter()
            .filter_map(|(&tid, &(sel, qty))| if sel { Some((tid, qty.max(1))) } else { None })
            .collect();

        match app.db.save_work_standard(
            modal.editing_id,
            &modal.code,
            &modal.title,
            &modal.description,
            &model_ids,
            Some(&tool_links),
        ) {
            Ok(ws_id) => {
                app.selected_ws_id = Some(ws_id);
                app.notify_ok(format!("Work Standard '{}' saved.", modal.code.trim()));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.ws_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.ws_modal = Some(modal);
    }
}
