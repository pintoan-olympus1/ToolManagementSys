use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};

use crate::app::{JigsToolsApp, ReceiveExistingModalState, RequestTabFilter};
use crate::models::{
    cents_to_editable_string, format_cents, parse_dollars_to_cents, RequestKind, RequestPriority,
    RequestStatus,
};
use crate::ui;

enum ReqAction {
    FulfillInternal(i64),
    CreateShortfallPurchase(usize),
    MarkOrdered(i64),
    OpenReceiveExisting(usize),
    OpenReceiveNew(usize),
    Cancel(i64),
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(
            RichText::new("Tool Requests (Internal Transfers & Purchase / Restock)")
                .color(p.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("+ New Purchase / Restock")
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(Color32::from_rgb(180, 83, 9)),
                )
                .clicked()
            {
                app.open_request_modal(
                    RequestKind::PurchaseRestock,
                    None,
                    None,
                    Some(1),
                    RequestPriority::Normal,
                );
            }
            if ui::primary_button(ui, "+ New Internal Request").clicked() {
                app.open_request_modal(
                    RequestKind::InternalTransfer,
                    None,
                    None,
                    Some(1),
                    RequestPriority::Normal,
                );
            }
        });
    });
    ui.add_space(8.0);

    // Filter tabs
    ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let tabs = [
                (RequestTabFilter::Active, "Active (Pending / Ordered)"),
                (RequestTabFilter::InternalTransfers, "Internal Transfers"),
                (RequestTabFilter::PurchaseRestock, "Purchase / Restock"),
                (RequestTabFilter::Completed, "Completed / Cancelled"),
                (RequestTabFilter::All, "All Requests"),
            ];
            for (tab, label) in tabs {
                ui.selectable_value(&mut app.requests_filter, tab, label);
            }
        });
    });

    ui.add_space(8.0);

    let filtered_indices: Vec<usize> = app
        .requests
        .iter()
        .enumerate()
        .filter(|(_, r)| match app.requests_filter {
            RequestTabFilter::All => true,
            RequestTabFilter::Active => {
                r.status == RequestStatus::Pending || r.status == RequestStatus::Ordered
            }
            RequestTabFilter::InternalTransfers => {
                r.request_kind == RequestKind::InternalTransfer
            }
            RequestTabFilter::PurchaseRestock => r.request_kind == RequestKind::PurchaseRestock,
            RequestTabFilter::Completed => matches!(
                r.status,
                RequestStatus::Fulfilled | RequestStatus::Received | RequestStatus::Cancelled
            ),
        })
        .map(|(i, _)| i)
        .collect();

    let mut action: Option<ReqAction> = None;

    ui::card_frame(ui).show(ui, |ui| {
        if filtered_indices.is_empty() {
            ui.set_min_height(140.0);
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("No requests match the selected filter.")
                        .color(p.text_secondary),
                );
            });
            return;
        }

        let avail_h = ui.available_height().max(260.0);
        ui.push_id("requests_main_table", |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .max_scroll_height(avail_h)
                .column(Column::exact(58.0)) // ID
                .column(Column::exact(140.0)) // Kind
                .column(Column::exact(112.0)) // Code
                .column(Column::remainder().at_least(150.0)) // Name & Note
                .column(Column::exact(115.0)) // Bench / WS
                .column(Column::exact(96.0)) // Qty / Central
                .column(Column::exact(96.0)) // Est Cost
                .column(Column::exact(88.0)) // Priority
                .column(Column::exact(98.0)) // Status
                .column(Column::exact(255.0)) // Actions
                .header(34.0, |mut header| {
                    for h in [
                        "Req#",
                        "Type",
                        "Code",
                        "Tool & Note",
                        "Bench / WS",
                        "Qty (Cent)",
                        "Est. Cost",
                        "Priority",
                        "Status",
                        "Actions",
                    ] {
                        header.col(|ui| {
                            ui.label(ui::strong_text(h).color(p.text_primary));
                        });
                    }
                })
                .body(|body| {
                    body.rows(52.0, filtered_indices.len(), |mut row| {
                        let req_idx = filtered_indices[row.index()];
                        let req = &app.requests[req_idx];

                        row.col(|ui| {
                            ui.label(
                                ui::strong_text(format!("#{}", req.id))
                                    .color(p.text_primary),
                            );
                        });
                        row.col(|ui| {
                            ui::request_kind_badge(ui, req.request_kind);
                        });
                        row.col(|ui| {
                            ui.label(
                                ui::strong_text(req.display_tool_code())
                                    .color(p.text_primary),
                            );
                        });
                        row.col(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(req.display_tool_name()).color(p.text_primary),
                                );
                                if !req.requester_note.is_empty() {
                                    ui.label(
                                        RichText::new(&req.requester_note)
                                            .size(13.0)
                                            .color(p.text_secondary),
                                    );
                                }
                            });
                        });
                        row.col(|ui| {
                            let target = match (
                                req.workbench_code.as_deref(),
                                req.work_standard_code.as_deref(),
                            ) {
                                (Some(wb), Some(ws)) => format!("{} ({})", wb, ws),
                                (Some(wb), None) => wb.to_string(),
                                (None, Some(ws)) => format!("Central ({})", ws),
                                (None, None) => "Central".to_string(),
                            };
                            ui.label(RichText::new(target).color(p.text_primary));
                        });
                        row.col(|ui| {
                            let qty_label = if let Some(c) = req.tool_central_qty {
                                format!("{} ({})", req.quantity, c)
                            } else {
                                format!("{} (New)", req.quantity)
                            };
                            ui.label(RichText::new(qty_label).color(p.text_primary));
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(format_cents(req.total_estimated_cost_cents()))
                                    .color(p.text_primary),
                            );
                        });
                        row.col(|ui| {
                            ui::priority_badge(ui, req.priority);
                        });
                        row.col(|ui| {
                            ui::status_badge(ui, req.status);
                        });
                        row.col(|ui| {
                            ui.horizontal(|ui| match req.request_kind {
                                RequestKind::InternalTransfer
                                    if req.status == RequestStatus::Pending =>
                                {
                                    let avail = req.tool_central_qty.unwrap_or(0);
                                    if avail >= req.quantity {
                                        if ui::success_compact_button(ui, "Fulfill -> Bench")
                                            .clicked()
                                        {
                                            action = Some(ReqAction::FulfillInternal(req.id));
                                        }
                                    } else if ui::compact_button(ui, "Request Shortfall").clicked()
                                    {
                                        action =
                                            Some(ReqAction::CreateShortfallPurchase(req_idx));
                                    }
                                    if ui::danger_compact_button(ui, "Cancel").clicked() {
                                        action = Some(ReqAction::Cancel(req.id));
                                    }
                                }
                                RequestKind::PurchaseRestock
                                    if req.status == RequestStatus::Pending
                                        || req.status == RequestStatus::Ordered =>
                                {
                                    if req.status == RequestStatus::Pending
                                        && ui::compact_button(ui, "Ordered").clicked()
                                    {
                                        action = Some(ReqAction::MarkOrdered(req.id));
                                    }
                                    if ui::primary_compact_button(ui, "Receive").clicked() {
                                        if req.tool_id.is_some() {
                                            action = Some(ReqAction::OpenReceiveExisting(req_idx));
                                        } else {
                                            action = Some(ReqAction::OpenReceiveNew(req_idx));
                                        }
                                    }
                                    if ui::danger_compact_button(ui, "Cancel").clicked() {
                                        action = Some(ReqAction::Cancel(req.id));
                                    }
                                }
                                _ => {
                                    ui.label(
                                        RichText::new(
                                            req.resolved_at.as_deref().unwrap_or(&req.created_at),
                                        )
                                        .size(13.0)
                                        .color(p.text_secondary),
                                    );
                                }
                            });
                        });
                    });
                });
        });
    });

    if let Some(act) = action {
        match act {
            ReqAction::FulfillInternal(id) => match app.db.fulfill_internal_request(id, "") {
                Ok(()) => {
                    app.notify_ok(format!(
                        "Internal request #{} fulfilled and transferred to workbench.",
                        id
                    ));
                    app.reload_all();
                }
                Err(e) => app.notify_err(e),
            },
            ReqAction::CreateShortfallPurchase(req_idx) => {
                if let Some(req) = app.requests.get(req_idx).cloned() {
                    let avail = req.tool_central_qty.unwrap_or(0);
                    let shortfall = (req.quantity - avail).max(1);
                    if let Some(tid) = req.tool_id {
                        if let Some(tool) = app.all_tools.iter().find(|t| t.id == tid).cloned() {
                            app.open_request_modal(
                                RequestKind::PurchaseRestock,
                                Some(&tool),
                                req.workbench_id,
                                Some(shortfall),
                                RequestPriority::High,
                            );
                            if let Some(ref mut rm) = app.request_modal {
                                rm.note =
                                    format!("Restock shortfall for internal request #{}", req.id);
                            }
                        }
                    }
                }
            }
            ReqAction::MarkOrdered(id) => match app.db.mark_purchase_ordered(id) {
                Ok(()) => {
                    app.notify_ok(format!("Request #{} marked as Ordered.", id));
                    app.reload_all();
                }
                Err(e) => app.notify_err(e),
            },
            ReqAction::OpenReceiveExisting(req_idx) => {
                if let Some(req) = app.requests.get(req_idx).cloned() {
                    app.receive_existing_modal = Some(ReceiveExistingModalState {
                        request_id: req.id,
                        tool_code: req.display_tool_code().to_string(),
                        tool_name: req.display_tool_name().to_string(),
                        received_qty: req.quantity,
                        unit_cost_str: cents_to_editable_string(req.estimated_unit_cost_cents),
                        notes: format!("Received from purchase request #{}", req.id),
                    });
                }
            }
            ReqAction::OpenReceiveNew(req_idx) => {
                if let Some(req) = app.requests.get(req_idx).cloned() {
                    app.open_receive_new_tool_modal(&req);
                }
            }
            ReqAction::Cancel(id) => match app.db.cancel_request(id) {
                Ok(()) => {
                    app.notify_ok(format!("Request #{} cancelled.", id));
                    app.reload_all();
                }
                Err(e) => app.notify_err(e),
            },
        }
    }
}

pub fn render_request_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.request_modal.take() else {
        return;
    };

    let mut keep_open = true;
    let mut submit = false;

    egui::Window::new("New Tool Request")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            ui.set_min_width(500.0);

            ui.horizontal(|ui| {
                ui.label("Request Type:");
                if ui
                    .radio_value(
                        &mut modal.kind,
                        RequestKind::InternalTransfer,
                        "Internal Transfer (Central -> Bench)",
                    )
                    .clicked()
                {
                    modal.use_existing_tool = true;
                }
                ui.radio_value(
                    &mut modal.kind,
                    RequestKind::PurchaseRestock,
                    "Purchase / Restock",
                );
            });
            ui.separator();
            ui.add_space(4.0);

            if modal.kind == RequestKind::PurchaseRestock {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut modal.use_existing_tool, true, "Existing Catalog Tool");
                    ui.radio_value(&mut modal.use_existing_tool, false, "Brand-New Tool");
                });
                ui.add_space(4.0);
            }

            egui::Grid::new("req_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    if modal.kind == RequestKind::InternalTransfer || modal.use_existing_tool {
                        ui.label("Catalog Tool *:");
                        let tool_text = modal
                            .tool_id
                            .and_then(|id| app.all_tools.iter().find(|t| t.id == id))
                            .map(|t| {
                                format!("{} — {} (Central: {})", t.code, t.name, t.central_qty)
                            })
                            .unwrap_or_else(|| "Select Tool...".to_string());

                        egui::ComboBox::from_id_salt("req_modal_tool_combo")
                            .selected_text(tool_text)
                            .width(305.0)
                            .show_ui(ui, |ui| {
                                for t in &app.all_tools {
                                    let label = format!(
                                        "{} — {} (Central: {})",
                                        t.code, t.name, t.central_qty
                                    );
                                    if ui
                                        .selectable_value(&mut modal.tool_id, Some(t.id), label)
                                        .clicked()
                                    {
                                        modal.estimated_cost_str =
                                            cents_to_editable_string(t.unit_cost_cents);
                                    }
                                }
                            });
                        ui.end_row();
                    } else {
                        ui.label("New Tool Code:");
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.new_tool_code)
                                .hint_text("e.g. GAU-NEW-01")
                                .desired_width(250.0),
                        );
                        ui.end_row();

                        ui.label("New Tool Name *:");
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.new_tool_name)
                                .hint_text("e.g. Digital Torque Meter")
                                .desired_width(250.0),
                        );
                        ui.end_row();
                    }

                    let wb_req_label = if modal.kind == RequestKind::InternalTransfer {
                        "Target Workbench *:"
                    } else {
                        "For Workbench (opt):"
                    };
                    ui.label(wb_req_label);
                    let wb_text = modal
                        .workbench_id
                        .and_then(|id| app.workbenches.iter().find(|w| w.id == id))
                        .map(|w| format!("{} — {}", w.code, w.name))
                        .unwrap_or_else(|| "None / Central Storage".to_string());

                    egui::ComboBox::from_id_salt("req_modal_wb_combo")
                        .selected_text(wb_text)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            if modal.kind == RequestKind::PurchaseRestock {
                                ui.selectable_value(
                                    &mut modal.workbench_id,
                                    None,
                                    "Central Storage Only",
                                );
                            }
                            for wb in &app.workbenches {
                                ui.selectable_value(
                                    &mut modal.workbench_id,
                                    Some(wb.id),
                                    format!("{} — {}", wb.code, wb.name),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Work Standard (opt):");
                    let ws_text = modal
                        .work_standard_id
                        .and_then(|id| app.work_standards.iter().find(|w| w.id == id))
                        .map(|w| format!("{} — {}", w.code, w.title))
                        .unwrap_or_else(|| "None".to_string());
                    egui::ComboBox::from_id_salt("req_modal_ws_combo")
                        .selected_text(ws_text)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut modal.work_standard_id, None, "None");
                            for ws in &app.work_standards {
                                ui.selectable_value(
                                    &mut modal.work_standard_id,
                                    Some(ws.id),
                                    format!("{} — {}", ws.code, ws.title),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Quantity *:");
                    ui.add(egui::DragValue::new(&mut modal.quantity).range(1..=100_000));
                    ui.end_row();

                    if modal.kind == RequestKind::PurchaseRestock {
                        ui.label("Est. Unit Cost ($):");
                        ui.add(
                            egui::TextEdit::singleline(&mut modal.estimated_cost_str)
                                .desired_width(130.0),
                        );
                        ui.end_row();
                    }

                    ui.label("Priority:");
                    egui::ComboBox::from_id_salt("req_modal_prio_combo")
                        .selected_text(modal.priority.as_str())
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for p_opt in RequestPriority::ALL {
                                ui.selectable_value(&mut modal.priority, *p_opt, p_opt.as_str());
                            }
                        });
                    ui.end_row();

                    ui.label("Notes:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.note)
                            .hint_text("Reason, urgency, or supplier info...")
                            .desired_width(305.0),
                    );
                    ui.end_row();
                });

            if modal.kind == RequestKind::InternalTransfer {
                if let Some(tid) = modal.tool_id {
                    if let Some(t) = app.all_tools.iter().find(|t| t.id == tid) {
                        ui.add_space(6.0);
                        if t.central_qty < modal.quantity {
                            ui.label(
                                RichText::new(format!(
                                    "Warning: Only {} available in Central Storage (short by {}). You can still submit the request, or switch to Purchase / Restock.",
                                    t.central_qty,
                                    modal.quantity - t.central_qty
                                ))
                                .size(13.5)
                                .strong()
                                .color(p.warning),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "Available in Central Storage: {} (ready to fulfill).",
                                    t.central_qty
                                ))
                                .size(13.5)
                                .strong()
                                .color(p.success),
                            );
                        }
                    }
                }
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Submit Request").clicked() {
                    submit = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if submit {
        let res = match modal.kind {
            RequestKind::InternalTransfer => {
                let Some(tool_id) = modal.tool_id else {
                    app.notify_err("Please select a tool from the catalog.");
                    app.request_modal = Some(modal);
                    return;
                };
                let Some(wb_id) = modal.workbench_id else {
                    app.notify_err("Please select a target workbench.");
                    app.request_modal = Some(modal);
                    return;
                };
                app.db.create_internal_request(
                    tool_id,
                    wb_id,
                    modal.work_standard_id,
                    modal.quantity,
                    modal.priority,
                    &modal.note,
                )
            }
            RequestKind::PurchaseRestock => {
                let est_cents = match parse_dollars_to_cents(&modal.estimated_cost_str) {
                    Ok(c) => c,
                    Err(e) => {
                        app.notify_err(e);
                        app.request_modal = Some(modal);
                        return;
                    }
                };
                if modal.use_existing_tool {
                    let Some(tool_id) = modal.tool_id else {
                        app.notify_err("Please select a catalog tool.");
                        app.request_modal = Some(modal);
                        return;
                    };
                    app.db.create_purchase_request(
                        Some(tool_id),
                        None,
                        None,
                        modal.workbench_id,
                        modal.work_standard_id,
                        modal.quantity,
                        est_cents,
                        modal.priority,
                        &modal.note,
                    )
                } else {
                    app.db.create_purchase_request(
                        None,
                        Some(&modal.new_tool_code),
                        Some(&modal.new_tool_name),
                        modal.workbench_id,
                        modal.work_standard_id,
                        modal.quantity,
                        est_cents,
                        modal.priority,
                        &modal.note,
                    )
                }
            }
        };

        match res {
            Ok(id) => {
                app.notify_ok(format!("Created Tool Request #{}.", id));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.request_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.request_modal = Some(modal);
    }
}

pub fn render_receive_existing_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.receive_existing_modal.take() else {
        return;
    };

    let mut keep_open = true;
    let mut submit = false;

    egui::Window::new(format!(
        "Receive Purchase Request #{}: {}",
        modal.request_id, modal.tool_code
    ))
    .collapsible(false)
    .resizable(false)
    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
    .show(ctx, |ui| {
        let p = ui::palette(ui);
        ui.set_min_width(400.0);
        ui.label(RichText::new(&modal.tool_name).strong().color(p.text_primary));
        ui.add_space(8.0);

        egui::Grid::new("receive_existing_grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Received Quantity:");
                ui.add(egui::DragValue::new(&mut modal.received_qty).range(1..=100_000));
                ui.end_row();

                ui.label("Actual Unit Cost ($):");
                ui.add(
                    egui::TextEdit::singleline(&mut modal.unit_cost_str).desired_width(130.0),
                );
                ui.end_row();

                ui.label("Notes:");
                ui.text_edit_singleline(&mut modal.notes);
                ui.end_row();
            });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui::primary_button(ui, "Confirm & Add to Central Storage").clicked() {
                submit = true;
            }
            if ui.button("Cancel").clicked() {
                keep_open = false;
            }
        });
    });

    if submit {
        let cost = match parse_dollars_to_cents(&modal.unit_cost_str) {
            Ok(c) => Some(c),
            Err(e) => {
                app.notify_err(e);
                app.receive_existing_modal = Some(modal);
                return;
            }
        };

        match app.db.receive_purchase_request_existing(
            modal.request_id,
            modal.received_qty,
            cost,
            &modal.notes,
        ) {
            Ok(()) => {
                app.notify_ok(format!(
                    "Received {} unit(s) for request #{} into Central Storage.",
                    modal.received_qty, modal.request_id
                ));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.receive_existing_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.receive_existing_modal = Some(modal);
    }
}
