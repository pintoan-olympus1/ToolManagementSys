use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use crate::app::{AppTab, JigsToolsApp};
use crate::models::{
    format_cents, parse_dollars_to_cents, RequestKind, RequestPriority, RequestStatus,
};
use crate::ui;

enum DashAction {
    RestockTool(usize),
    QuickReceiveTool(usize),
    FulfillInternal(i64),
    ReceiveExisting(usize),
    OpenNewToolModalForReq(usize),
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Dashboard & Low-Storage Alerts").color(p.text_primary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Refresh").clicked() {
                app.reload_all();
            }
        });
    });
    ui.add_space(8.0);

    // Empty database onboarding card
    if app.stats.total_tools == 0 {
        ui::highlight_frame(p.accent, p.bg_selected).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Welcome to Jigs & Tools Management System")
                            .size(18.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new("Your catalog is currently empty. Add tools manually or load sample manufacturing data (Models, Work Standards 1-3, Jigs, Workbenches, and Low-Stock Alerts).")
                            .size(14.0)
                            .color(p.text_secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::primary_button(ui, "Load Sample Data").clicked() {
                        match app.db.seed_sample_data() {
                            Ok(()) => {
                                app.notify_ok("Sample manufacturing data loaded.");
                                app.reload_all();
                            }
                            Err(e) => app.notify_err(e),
                        }
                    }
                    if ui.button("+ Add First Tool").clicked() {
                        app.open_new_tool_modal();
                    }
                });
            });
        });
        ui.add_space(10.0);
    }

    // KPI Cards Row
    let kpis = [
        (
            "Catalog Items",
            app.stats.total_tools.to_string(),
            p.text_primary,
        ),
        (
            "Central Storage Qty",
            app.stats.central_units.to_string(),
            p.accent_text,
        ),
        (
            "Workbench Qty",
            app.stats.workbench_units.to_string(),
            p.teal_text,
        ),
        (
            "Total Inventory Value",
            format_cents(app.stats.total_value_cents),
            p.success,
        ),
        (
            "Low / Out-of-Stock",
            format!(
                "{} ({} out)",
                app.stats.total_alert_count(),
                app.stats.out_of_stock_count
            ),
            if app.stats.total_alert_count() > 0 {
                p.danger
            } else {
                p.success
            },
        ),
        (
            "Active Requests",
            app.stats.pending_requests_count.to_string(),
            if app.stats.pending_requests_count > 0 {
                p.warning
            } else {
                p.text_secondary
            },
        ),
    ];

    ui.columns(6, |cols| {
        for (idx, (label, value, color)) in kpis.iter().enumerate() {
            ui::card_frame(&cols[idx]).show(&mut cols[idx], |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(*label).size(13.0).color(p.text_secondary).strong());
                ui.add_space(4.0);
                ui.label(ui::strong_text(value).size(22.0).color(*color));
            });
        }
    });

    ui.add_space(12.0);

    let mut action: Option<DashAction> = None;

    // Low-Storage Alerts Section
    ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                ui::strong_text("Low-Storage Alerts (Central Storage)")
                    .size(17.0)
                    .color(p.text_primary),
            );
            if app.low_stock_tools.is_empty() {
                ui::alert_badge(ui, None);
            } else {
                let (bg, fg) = if p.dark_mode {
                    (
                        egui::Color32::from_rgb(127, 29, 29),
                        egui::Color32::from_rgb(254, 226, 226),
                    )
                } else {
                    (
                        egui::Color32::from_rgb(254, 226, 226),
                        egui::Color32::from_rgb(153, 27, 27),
                    )
                };
                ui::badge(
                    ui,
                    &format!("{} Attention Needed", app.low_stock_tools.len()),
                    bg,
                    fg,
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::compact_button(ui, "Open Full Catalog ->").clicked() {
                    app.catalog_filter.low_stock_only = true;
                    app.active_tab = AppTab::Catalog;
                    app.reload_all();
                }
            });
        });
        ui.add_space(8.0);

        if app.low_stock_tools.is_empty() {
            ui.label(
                RichText::new(
                    "No tools are currently at or below their minimum Central Storage threshold.",
                )
                .color(p.text_secondary),
            );
        } else {
            let max_h = (app.low_stock_tools.len() as f32 * 50.0 + 40.0).min(265.0);
            ui.push_id("dash_alerts_table", |ui| {
                TableBuilder::new(ui)
                    .striped(true)
                    .max_scroll_height(max_h)
                    .column(Column::exact(48.0))
                    .column(Column::exact(120.0))
                    .column(Column::remainder().at_least(160.0))
                    .column(Column::exact(110.0))
                    .column(Column::exact(110.0))
                    .column(Column::exact(85.0))
                    .column(Column::exact(95.0))
                    .column(Column::exact(120.0))
                    .column(Column::exact(245.0))
                    .header(32.0, |mut header| {
                        for title in [
                            "Img",
                            "Code",
                            "Tool Name",
                            "Central Bin",
                            "Central / Min",
                            "At Bench",
                            "Unit Cost",
                            "Status",
                            "Actions",
                        ] {
                            header.col(|ui| {
                                ui.label(ui::strong_text(title).color(p.text_primary));
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(48.0, app.low_stock_tools.len(), |mut row| {
                            let idx = row.index();
                            let tool = &app.low_stock_tools[idx];
                            let alert = tool.alert_level();
                            let img = tool.image_path.clone();
                            let code = tool.code.clone();
                            let name = tool.name.clone();
                            let loc = tool.central_location.clone();
                            let c_qty = tool.central_qty;
                            let min_qty = tool.min_central_qty;
                            let wb_qty = tool.workbench_qty;
                            let cost = format_cents(tool.unit_cost_cents);

                            row.col(|ui| {
                                app.images.show_thumbnail(ui, img.as_deref(), 40.0);
                            });
                            row.col(|ui| {
                                ui.label(ui::strong_text(code).color(p.text_primary));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(name).color(p.text_primary));
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(if loc.is_empty() { "-" } else { &loc })
                                        .color(p.text_secondary),
                                );
                            });
                            row.col(|ui| {
                                let color = if c_qty == 0 { p.danger } else { p.warning };
                                ui.label(
                                    RichText::new(format!("{} / {}", c_qty, min_qty))
                                        .strong()
                                        .color(color),
                                );
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(wb_qty.to_string()).color(p.text_primary),
                                );
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(cost).color(p.text_primary));
                            });
                            row.col(|ui| {
                                ui::alert_badge(ui, alert);
                            });
                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    if ui::compact_button(ui, "Request Restock").clicked() {
                                        action = Some(DashAction::RestockTool(idx));
                                    }
                                    if ui::primary_compact_button(ui, "+ Receive").clicked() {
                                        action = Some(DashAction::QuickReceiveTool(idx));
                                    }
                                });
                            });
                        });
                    });
            });
        }
    });

    ui.add_space(12.0);

    // Bottom split: Pending Requests + Recent Movements
    let avail_h = ui.available_height().max(210.0);
    ui.columns(2, |cols| {
        // Left: Active Tool Requests
        ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
            ui.set_min_height(avail_h - 30.0);
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("Active Tool Requests")
                        .size(16.5)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::compact_button(ui, "View All Requests ->").clicked() {
                        app.active_tab = AppTab::Requests;
                    }
                });
            });
            ui.add_space(8.0);

            let active_indices: Vec<usize> = app
                .requests
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.status == RequestStatus::Pending || r.status == RequestStatus::Ordered
                })
                .map(|(i, _)| i)
                .collect();

            if active_indices.is_empty() {
                ui.label(RichText::new("No pending requests.").color(p.text_secondary));
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("dash_req_scroll")
                    .max_height((avail_h - 95.0).max(120.0))
                    .show(ui, |ui| {
                        for &req_idx in &active_indices {
                            let req = &app.requests[req_idx];
                            ui::subcard_frame(ui, false).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui::priority_badge(ui, req.priority);
                                    ui::status_badge(ui, req.status);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} — {} (x{})",
                                            req.display_tool_code(),
                                            req.display_tool_name(),
                                            req.quantity
                                        ))
                                        .strong()
                                        .color(p.text_primary),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let target = match req.request_kind {
                                        RequestKind::InternalTransfer => format!(
                                            "Internal -> {}  (Central avail: {})",
                                            req.workbench_code.as_deref().unwrap_or("-"),
                                            req.tool_central_qty.unwrap_or(0)
                                        ),
                                        RequestKind::PurchaseRestock => format!(
                                            "Purchase / Restock • Est {}",
                                            format_cents(req.total_estimated_cost_cents())
                                        ),
                                    };
                                    ui.label(
                                        RichText::new(target)
                                            .size(13.5)
                                            .color(p.text_secondary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| match req.request_kind {
                                            RequestKind::InternalTransfer => {
                                                let can_fulfill =
                                                    req.tool_central_qty.unwrap_or(0)
                                                        >= req.quantity;
                                                if ui
                                                    .add_enabled(
                                                        can_fulfill,
                                                        egui::Button::new(
                                                            RichText::new("Fulfill")
                                                                .size(13.5)
                                                                .strong(),
                                                        ),
                                                    )
                                                    .clicked()
                                                {
                                                    action =
                                                        Some(DashAction::FulfillInternal(req.id));
                                                }
                                            }
                                            RequestKind::PurchaseRestock => {
                                                if ui::primary_compact_button(ui, "Receive")
                                                    .clicked()
                                                {
                                                    if req.tool_id.is_some() {
                                                        action = Some(DashAction::ReceiveExisting(
                                                            req_idx,
                                                        ));
                                                    } else {
                                                        action = Some(
                                                            DashAction::OpenNewToolModalForReq(
                                                                req_idx,
                                                            ),
                                                        );
                                                    }
                                                }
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

        // Right: Recent Stock Movements
        ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
            ui.set_min_height(avail_h - 30.0);
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("Recent Stock Movements")
                        .size(16.5)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::compact_button(ui, "Open Storage Ledger ->").clicked() {
                        app.active_tab = AppTab::Storage;
                    }
                });
            });
            ui.add_space(8.0);

            if app.movements.is_empty() {
                ui.label(
                    RichText::new("No stock movements recorded yet.").color(p.text_secondary),
                );
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("dash_mov_scroll")
                    .max_height((avail_h - 95.0).max(120.0))
                    .show(ui, |ui| {
                        for mov in app.movements.iter().take(12) {
                            ui.horizontal(|ui| {
                                ui::movement_badge(ui, mov.movement_type);
                                ui.label(
                                    ui::strong_text(&mov.tool_code)
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    RichText::new(format!("x{}", mov.quantity))
                                        .color(p.text_primary),
                                );
                                let route = match (
                                    mov.from_workbench_code.as_deref(),
                                    mov.to_workbench_code.as_deref(),
                                ) {
                                    (None, Some(to)) => format!("Central -> {}", to),
                                    (Some(from), None) => format!("{} -> Central", from),
                                    (Some(from), Some(to)) => format!("{} -> {}", from, to),
                                    (None, None) => "Central".to_string(),
                                };
                                ui.label(
                                    RichText::new(route).size(13.5).color(p.text_secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(&mov.created_at)
                                                .size(13.0)
                                                .color(p.text_secondary),
                                        );
                                    },
                                );
                            });
                            ui.separator();
                        }
                    });
            }
        });
    });

    if let Some(act) = action {
        match act {
            DashAction::RestockTool(idx) => {
                if let Some(tool) = app.low_stock_tools.get(idx).cloned() {
                    let suggested = (tool.min_central_qty * 2 - tool.central_qty).max(1);
                    app.open_request_modal(
                        RequestKind::PurchaseRestock,
                        Some(&tool),
                        None,
                        Some(suggested),
                        if tool.central_qty == 0 {
                            RequestPriority::Urgent
                        } else {
                            RequestPriority::High
                        },
                    );
                }
            }
            DashAction::QuickReceiveTool(idx) => {
                if let Some(tool) = app.low_stock_tools.get(idx).cloned() {
                    app.open_quick_restock(&tool);
                }
            }
            DashAction::FulfillInternal(req_id) => {
                match app.db.fulfill_internal_request(req_id, "Fulfilled from Dashboard") {
                    Ok(()) => {
                        app.notify_ok(format!(
                            "Request #{} fulfilled and transferred to workbench.",
                            req_id
                        ));
                        app.reload_all();
                    }
                    Err(e) => app.notify_err(e),
                }
            }
            DashAction::ReceiveExisting(req_idx) => {
                if let Some(req) = app.requests.get(req_idx).cloned() {
                    app.receive_existing_modal = Some(crate::app::ReceiveExistingModalState {
                        request_id: req.id,
                        tool_code: req.display_tool_code().to_string(),
                        tool_name: req.display_tool_name().to_string(),
                        received_qty: req.quantity,
                        unit_cost_str: crate::models::cents_to_editable_string(
                            req.estimated_unit_cost_cents,
                        ),
                        notes: format!("Received purchase request #{}", req.id),
                    });
                }
            }
            DashAction::OpenNewToolModalForReq(req_idx) => {
                if let Some(req) = app.requests.get(req_idx).cloned() {
                    app.open_receive_new_tool_modal(&req);
                }
            }
        }
    }
}

pub fn render_quick_restock_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.quick_restock_modal.take() else {
        return;
    };

    let mut keep_open = true;
    let mut submit = false;

    egui::Window::new(format!("Quick Receive into Central: {}", modal.tool_code))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            ui.set_min_width(390.0);
            ui.label(
                RichText::new(&modal.tool_name)
                    .strong()
                    .color(p.text_primary),
            );
            ui.label(
                RichText::new(format!("Current Central Qty: {}", modal.current_central_qty))
                    .size(13.5)
                    .color(p.text_secondary),
            );
            ui.add_space(8.0);

            egui::Grid::new("quick_restock_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Quantity Received:");
                    ui.add(egui::DragValue::new(&mut modal.add_qty).range(1..=100_000));
                    ui.end_row();

                    ui.label("Update Unit Cost ($):");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut modal.update_cost, "");
                        ui.add_enabled(
                            modal.update_cost,
                            egui::TextEdit::singleline(&mut modal.unit_cost_str).desired_width(110.0),
                        );
                    });
                    ui.end_row();

                    ui.label("Notes:");
                    ui.text_edit_singleline(&mut modal.notes);
                    ui.end_row();
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Add to Central Storage").clicked() {
                    submit = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if submit {
        let new_cost = if modal.update_cost {
            match parse_dollars_to_cents(&modal.unit_cost_str) {
                Ok(c) => Some(c),
                Err(e) => {
                    app.notify_err(e);
                    app.quick_restock_modal = Some(modal);
                    return;
                }
            }
        } else {
            None
        };

        match app
            .db
            .restock_central(modal.tool_id, modal.add_qty, new_cost, None, &modal.notes)
        {
            Ok(()) => {
                app.notify_ok(format!(
                    "Added {} unit(s) of {} to Central Storage.",
                    modal.add_qty, modal.tool_code
                ));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.quick_restock_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.quick_restock_modal = Some(modal);
    }
}
