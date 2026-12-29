use eframe::egui::{self, RichText};
use egui_extras::{Column, TableBuilder};

use crate::app::{
    CentralStorageModalState, ConfirmDelete, JigsToolsApp, WorkbenchModalState,
    WorkbenchPositionModalState,
};
use crate::models::{
    format_cents, next_central_storage_code, next_workbench_code, parse_dollars_to_cents,
    CentralStorage, MovementType, Workbench, WorkbenchPosition,
};
use crate::ui;

enum StorageAction {
    EditCentralStorage(CentralStorage),
    DeleteCentralStorage(i64, String),
    EditWorkbench(Workbench),
    DeleteWorkbench(i64, String),
    SelectWorkbench(Option<i64>),
    EditWorkbenchItemPosition {
        workbench_id: i64,
        workbench_code: String,
        tool_id: i64,
        tool_code: String,
        current_position: String,
    },
    ReturnItemToCentral {
        tool_id: i64,
        workbench_id: i64,
        qty: i64,
        label: String,
    },
    PrepTransferFromBench {
        tool_id: i64,
        workbench_id: i64,
    },
    ExecuteFormMovement,
}

pub fn render(app: &mut JigsToolsApp, ui: &mut egui::Ui) {
    let p = ui::palette(ui);

    ui.horizontal(|ui| {
        ui.heading(
            RichText::new("Central Storage, Workbenches & Stock Movements").color(p.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui::primary_button(ui, "+ New Workbench").clicked() {
                let suggested = next_workbench_code(&app.workbenches);
                app.workbench_modal = Some(WorkbenchModalState {
                    editing_id: None,
                    code: suggested,
                    name: String::new(),
                    location_area: String::new(),
                });
            }
            if ui::compact_button(ui, "+ New Central Storage").clicked() {
                let suggested = next_central_storage_code(&app.central_storages);
                app.central_storage_modal = Some(CentralStorageModalState {
                    editing_id: None,
                    code: suggested,
                    name: String::new(),
                    location_area: String::new(),
                });
            }
        });
    });
    ui.add_space(6.0);

    let mut action: Option<StorageAction> = None;

    // Compact Central Storage Locations Strip (SCA050, SCA051, ...)
    ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                ui::strong_text("Central Storages (Loc-Drw-Col-Line):")
                    .size(14.0)
                    .color(p.text_primary),
            );
            if app.central_storages.is_empty() {
                ui.label(
                    RichText::new("None configured yet — click '+ New Central Storage'.")
                        .size(13.0)
                        .color(p.text_secondary),
                );
            } else {
                for cs in &app.central_storages {
                    ui::subcard_frame(ui, false).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui::code_badge(ui, &cs.code);
                            ui.label(
                                RichText::new(format!(
                                    "{} ({} tool{})",
                                    cs.name,
                                    cs.tool_count,
                                    if cs.tool_count == 1 { "" } else { "s" }
                                ))
                                .size(13.0)
                                .color(p.text_secondary),
                            );
                            if ui::compact_button(ui, "Edit").clicked() {
                                action = Some(StorageAction::EditCentralStorage(cs.clone()));
                            }
                            if ui::danger_compact_button(ui, "X").clicked() {
                                action = Some(StorageAction::DeleteCentralStorage(
                                    cs.id,
                                    format!("{} ({})", cs.code, cs.name),
                                ));
                            }
                        });
                    });
                }
            }
        });
    });
    ui.add_space(8.0);

    // Top section: Left = Workbenches & Bench Inventory, Right = Execute Stock Movement
    ui.columns(2, |cols| {
        // Left: Workbenches & Items Stationed There
        ui::card_frame(&cols[0]).show(&mut cols[0], |ui| {
            ui.set_min_height(355.0);
            ui.horizontal(|ui| {
                ui.label(
                    ui::strong_text("Workbenches Inventory")
                        .size(17.0)
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(app.selected_workbench_id.is_none(), "All Benches")
                        .clicked()
                    {
                        action = Some(StorageAction::SelectWorkbench(None));
                    }
                });
            });
            ui.add_space(6.0);

            if app.workbenches.is_empty() {
                ui.label(
                    RichText::new("No workbenches configured yet. Click '+ New Workbench' to add WB-01, WB-02, etc.")
                        .color(p.text_secondary),
                );
            } else {
                egui::ScrollArea::horizontal()
                    .id_salt("wb_chips_scroll")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for wb in &app.workbenches {
                                let selected = app.selected_workbench_id == Some(wb.id);
                                ui::subcard_frame(ui, selected).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .selectable_label(
                                                selected,
                                                RichText::new(&wb.code)
                                                    .strong()
                                                    .color(p.text_primary),
                                            )
                                            .clicked()
                                        {
                                            action = Some(StorageAction::SelectWorkbench(Some(
                                                wb.id,
                                            )));
                                        }
                                        if ui::compact_button(ui, "Edit").clicked() {
                                            action =
                                                Some(StorageAction::EditWorkbench(wb.clone()));
                                        }
                                        if ui::danger_compact_button(ui, "X").clicked() {
                                            action = Some(StorageAction::DeleteWorkbench(
                                                wb.id,
                                                format!("{} ({})", wb.code, wb.name),
                                            ));
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{} • {} units ({})",
                                            wb.name,
                                            wb.total_units,
                                            format_cents(wb.total_value_cents)
                                        ))
                                        .size(13.5)
                                        .color(p.text_secondary),
                                    );
                                });
                            }
                        });
                    });
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            if app.workbench_stock.is_empty() {
                ui.label(
                    RichText::new("No tools currently stationed at the selected workbench(es).")
                        .color(p.text_secondary),
                );
            } else {
                ui.push_id("wb_stock_table", |ui| {
                    TableBuilder::new(ui)
                        .striped(true)
                        .max_scroll_height(200.0)
                        .column(Column::exact(68.0)) // Bench
                        .column(Column::exact(88.0)) // Position (WSBxxx-DD)
                        .column(Column::exact(96.0)) // Tool Code
                        .column(Column::remainder().at_least(95.0)) // Tool Name
                        .column(Column::exact(42.0)) // Qty
                        .column(Column::exact(76.0)) // Value
                        .column(Column::exact(186.0)) // Actions
                        .header(30.0, |mut header| {
                            for h in ["Bench", "Position", "Code", "Tool", "Qty", "Value", "Actions"] {
                                header.col(|ui| {
                                    ui.label(ui::strong_text(h).color(p.text_primary));
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(38.0, app.workbench_stock.len(), |mut row| {
                                let idx = row.index();
                                let item = &app.workbench_stock[idx];
                                let wb_id = item.workbench_id;
                                let tool_id = item.tool_id;
                                let wb_code = item.workbench_code.clone();
                                let pos = item.position.clone();
                                let t_code = item.tool_code.clone();
                                let t_name = item.tool_name.clone();
                                let qty = item.quantity;
                                let val = format_cents(item.total_value_cents());

                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(&wb_code).strong().color(p.text_primary),
                                    );
                                });
                                row.col(|ui| {
                                    if pos.is_empty() {
                                        ui.label(RichText::new("-").color(p.text_secondary));
                                    } else {
                                        let lbl = ui.label(
                                            RichText::new(&pos)
                                                .strong()
                                                .color(p.accent_text),
                                        );
                                        if let Some(wp) = WorkbenchPosition::parse(&pos) {
                                            lbl.on_hover_text(wp.describe());
                                        }
                                    }
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(&t_code).color(p.text_primary));
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(&t_name).color(p.text_primary));
                                });
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(qty.to_string())
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(&val).color(p.text_primary));
                                });
                                row.col(|ui| {
                                    ui.horizontal(|ui| {
                                        if ui::compact_button(ui, "Pos").clicked() {
                                            action =
                                                Some(StorageAction::EditWorkbenchItemPosition {
                                                    workbench_id: wb_id,
                                                    workbench_code: wb_code.clone(),
                                                    tool_id,
                                                    tool_code: t_code.clone(),
                                                    current_position: pos.clone(),
                                                });
                                        }
                                        if ui::compact_button(ui, "Return 1").clicked() {
                                            action = Some(StorageAction::ReturnItemToCentral {
                                                tool_id,
                                                workbench_id: wb_id,
                                                qty: 1,
                                                label: format!("{} from {}", t_code, wb_code),
                                            });
                                        }
                                        if ui::compact_button(ui, "Move").clicked() {
                                            action = Some(StorageAction::PrepTransferFromBench {
                                                tool_id,
                                                workbench_id: wb_id,
                                            });
                                        }
                                    });
                                });
                            });
                        });
                });
            }
        });

        // Right: Execute Stock Movement Card
        ui::card_frame(&cols[1]).show(&mut cols[1], |ui| {
            ui.set_min_height(355.0);
            ui.label(
                ui::strong_text("Execute Stock Movement")
                    .size(17.0)
                    .color(p.text_primary),
            );
            ui.add_space(8.0);

            if app.all_tools.is_empty() {
                ui.label(
                    RichText::new("Add at least one tool to the Catalog first.")
                        .color(p.text_secondary),
                );
                ui.add_space(8.0);
                if ui::primary_button(ui, "+ New EXJIG (Unmarked Jig)").clicked() {
                    app.open_new_exjig_modal();
                }
                return;
            }

            egui::Grid::new("movement_form_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Movement Type:");
                    egui::ComboBox::from_id_salt("mv_type_combo")
                        .selected_text(app.transfer_form.movement_type.label())
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for mt in MovementType::ALL {
                                ui.selectable_value(
                                    &mut app.transfer_form.movement_type,
                                    *mt,
                                    mt.label(),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Tool / Jig:");
                    let selected_tool = app
                        .transfer_form
                        .tool_id
                        .and_then(|id| app.all_tools.iter().find(|t| t.id == id));
                    let tool_text = selected_tool
                        .map(|t| format!("{} — {} (Central: {})", t.code, t.name, t.central_qty))
                        .unwrap_or_else(|| "Select Tool...".to_string());

                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("mv_tool_combo")
                            .selected_text(tool_text)
                            .width(245.0)
                            .show_ui(ui, |ui| {
                                for t in &app.all_tools {
                                    let label = format!(
                                        "{} — {} (Central: {})",
                                        t.code, t.name, t.central_qty
                                    );
                                    if ui
                                        .selectable_value(
                                            &mut app.transfer_form.tool_id,
                                            Some(t.id),
                                            label,
                                        )
                                        .clicked()
                                    {
                                        app.transfer_form.new_central_qty = t.central_qty;
                                        app.transfer_form.unit_cost_str =
                                            crate::models::cents_to_editable_string(
                                                t.unit_cost_cents,
                                            );
                                    }
                                }
                            });
                        if ui::compact_button(ui, "+ EXJIG")
                            .on_hover_text(
                                "Create a new unmarked jig with an auto-generated EXJIGxxx reference",
                            )
                            .clicked()
                        {
                            app.open_new_exjig_modal();
                        }
                    });
                    ui.end_row();

                    let mt = app.transfer_form.movement_type;

                    if mt == MovementType::WorkbenchToCentral
                        || mt == MovementType::WorkbenchToWorkbench
                    {
                        ui.label("From Workbench:");
                        let from_text = app
                            .transfer_form
                            .from_workbench_id
                            .and_then(|id| app.workbenches.iter().find(|w| w.id == id))
                            .map(|w| format!("{} — {}", w.code, w.name))
                            .unwrap_or_else(|| "Select Workbench...".to_string());
                        egui::ComboBox::from_id_salt("mv_from_wb_combo")
                            .selected_text(from_text)
                            .width(250.0)
                            .show_ui(ui, |ui| {
                                for wb in &app.workbenches {
                                    ui.selectable_value(
                                        &mut app.transfer_form.from_workbench_id,
                                        Some(wb.id),
                                        format!("{} — {}", wb.code, wb.name),
                                    );
                                }
                            });
                        ui.end_row();
                    }

                    if mt == MovementType::CentralToWorkbench
                        || mt == MovementType::WorkbenchToWorkbench
                    {
                        ui.label("To Workbench:");
                        let to_text = app
                            .transfer_form
                            .to_workbench_id
                            .and_then(|id| app.workbenches.iter().find(|w| w.id == id))
                            .map(|w| format!("{} — {}", w.code, w.name))
                            .unwrap_or_else(|| "Select Workbench...".to_string());
                        egui::ComboBox::from_id_salt("mv_to_wb_combo")
                            .selected_text(to_text)
                            .width(250.0)
                            .show_ui(ui, |ui| {
                                for wb in &app.workbenches {
                                    if ui
                                        .selectable_value(
                                            &mut app.transfer_form.to_workbench_id,
                                            Some(wb.id),
                                            format!("{} — {}", wb.code, wb.name),
                                        )
                                        .clicked()
                                    {
                                        app.transfer_form.wb_loc_code = wb.code.clone();
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Bench Pos (Loc-Drw):");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.transfer_form.wb_loc_code)
                                    .hint_text("WSB001")
                                    .desired_width(82.0),
                            );
                            ui.label("Drw:");
                            ui.add(
                                egui::DragValue::new(&mut app.transfer_form.wb_drawer)
                                    .range(0..=99),
                            );
                            let preview = if app.transfer_form.wb_drawer == 0 {
                                "(no drawer)".to_string()
                            } else {
                                WorkbenchPosition {
                                    location: app.transfer_form.wb_loc_code.clone(),
                                    drawer: app.transfer_form.wb_drawer,
                                }
                                .format_code()
                            };
                            ui.label(
                                RichText::new(preview)
                                    .size(12.5)
                                    .color(p.accent_text)
                                    .strong(),
                            );
                        });
                        ui.end_row();
                    }

                    if mt == MovementType::CentralAdjustment {
                        ui.label("New Central Qty:");
                        ui.add(
                            egui::DragValue::new(&mut app.transfer_form.new_central_qty)
                                .range(0..=1_000_000),
                        );
                        ui.end_row();
                    } else {
                        ui.label("Quantity:");
                        ui.add(
                            egui::DragValue::new(&mut app.transfer_form.quantity)
                                .range(1..=100_000),
                        );
                        ui.end_row();
                    }

                    if mt == MovementType::CentralRestock {
                        ui.label("Update Unit Cost ($):");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut app.transfer_form.update_cost_on_restock, "");
                            ui.add_enabled(
                                app.transfer_form.update_cost_on_restock,
                                egui::TextEdit::singleline(&mut app.transfer_form.unit_cost_str)
                                    .desired_width(110.0),
                            );
                        });
                        ui.end_row();
                    }

                    ui.label("Notes:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.transfer_form.notes)
                            .hint_text("Reason, PO#, operator, or job ref...")
                            .desired_width(310.0),
                    );
                    ui.end_row();
                });

            // Live availability hint
            if let Some(tid) = app.transfer_form.tool_id {
                if let Some(t) = app.all_tools.iter().find(|t| t.id == tid) {
                    ui.add_space(6.0);
                    let mut bench_avail = 0;
                    if let Some(fwb) = app.transfer_form.from_workbench_id {
                        if let Ok(items) = app.db.list_workbench_stock(Some(fwb)) {
                            bench_avail = items
                                .iter()
                                .find(|i| i.tool_id == tid)
                                .map(|i| i.quantity)
                                .unwrap_or(0);
                        }
                    }
                    ui.label(
                        RichText::new(format!(
                            "Central Available: {} (Bin: {})  |  Total at Benches: {}  |  Source Bench Qty: {}",
                            t.central_qty,
                            if t.central_location.is_empty() { "-" } else { &t.central_location },
                            t.workbench_qty,
                            bench_avail
                        ))
                        .size(13.5)
                        .color(p.text_secondary),
                    );
                }
            }

            ui.add_space(12.0);
            if ui::primary_button(ui, "Execute Stock Movement").clicked() {
                action = Some(StorageAction::ExecuteFormMovement);
            }
        });
    });

    ui.add_space(12.0);

    // Bottom Section: Stock Movements Ledger
    let mut ledger_filter_changed = false;
    ui::card_frame(ui).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                ui::strong_text("Stock Movements Ledger")
                    .size(17.0)
                    .color(p.text_primary),
            );
            ui.separator();

            ui.label(RichText::new("Tool:").strong().color(p.text_primary));
            let t_label = app
                .movement_filter_tool_id
                .and_then(|id| app.all_tools.iter().find(|t| t.id == id))
                .map(|t| t.code.clone())
                .unwrap_or_else(|| "All Tools".to_string());
            egui::ComboBox::from_id_salt("ledger_tool_filter")
                .selected_text(t_label)
                .width(150.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.movement_filter_tool_id, None, "All Tools")
                        .clicked()
                    {
                        ledger_filter_changed = true;
                    }
                    for t in &app.all_tools {
                        if ui
                            .selectable_value(
                                &mut app.movement_filter_tool_id,
                                Some(t.id),
                                format!("{} - {}", t.code, t.name),
                            )
                            .clicked()
                        {
                            ledger_filter_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Workbench:").strong().color(p.text_primary));
            let wb_label = app
                .movement_filter_wb_id
                .and_then(|id| app.workbenches.iter().find(|w| w.id == id))
                .map(|w| w.code.clone())
                .unwrap_or_else(|| "All Benches".to_string());
            egui::ComboBox::from_id_salt("ledger_wb_filter")
                .selected_text(wb_label)
                .width(140.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.movement_filter_wb_id, None, "All Benches")
                        .clicked()
                    {
                        ledger_filter_changed = true;
                    }
                    for wb in &app.workbenches {
                        if ui
                            .selectable_value(
                                &mut app.movement_filter_wb_id,
                                Some(wb.id),
                                format!("{} - {}", wb.code, wb.name),
                            )
                            .clicked()
                        {
                            ledger_filter_changed = true;
                        }
                    }
                });

            ui.label(RichText::new("Type:").strong().color(p.text_primary));
            let mt_label = app
                .movement_filter_type
                .map(|m| m.label())
                .unwrap_or("All Types");
            egui::ComboBox::from_id_salt("ledger_mt_filter")
                .selected_text(mt_label)
                .width(175.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut app.movement_filter_type, None, "All Types")
                        .clicked()
                    {
                        ledger_filter_changed = true;
                    }
                    for mt in MovementType::ALL {
                        if ui
                            .selectable_value(
                                &mut app.movement_filter_type,
                                Some(*mt),
                                mt.label(),
                            )
                            .clicked()
                        {
                            ledger_filter_changed = true;
                        }
                    }
                });

            if ui::compact_button(ui, "Reset").clicked() {
                app.movement_filter_tool_id = None;
                app.movement_filter_wb_id = None;
                app.movement_filter_type = None;
                ledger_filter_changed = true;
            }
        });

        ui.add_space(6.0);

        if app.movements.is_empty() {
            ui.label(
                RichText::new("No movement records match the selected filters.")
                    .color(p.text_secondary),
            );
        } else {
            let avail_h = ui.available_height().max(180.0);
            ui.push_id("movements_ledger_table", |ui| {
                TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .max_scroll_height(avail_h)
                    .column(Column::exact(160.0)) // Timestamp
                    .column(Column::exact(145.0)) // Type
                    .column(Column::exact(115.0)) // Code
                    .column(Column::exact(170.0)) // Name
                    .column(Column::exact(155.0)) // Route
                    .column(Column::exact(60.0)) // Qty
                    .column(Column::exact(70.0)) // Req #
                    .column(Column::remainder().at_least(120.0)) // Notes
                    .header(32.0, |mut header| {
                        for h in [
                            "Date / Time",
                            "Movement",
                            "Tool Code",
                            "Tool Name",
                            "From -> To",
                            "Qty",
                            "Req #",
                            "Notes",
                        ] {
                            header.col(|ui| {
                                ui.label(ui::strong_text(h).color(p.text_primary));
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(36.0, app.movements.len(), |mut row| {
                            let m = &app.movements[row.index()];
                            let route = match (
                                m.from_workbench_code.as_deref(),
                                m.to_workbench_code.as_deref(),
                            ) {
                                (None, Some(to)) => format!("Central -> {}", to),
                                (Some(from), None) => format!("{} -> Central", from),
                                (Some(from), Some(to)) => format!("{} -> {}", from, to),
                                (None, None) => "Central Storage".to_string(),
                            };

                            row.col(|ui| {
                                ui.label(
                                    RichText::new(&m.created_at)
                                        .size(13.5)
                                        .color(p.text_secondary),
                                );
                            });
                            row.col(|ui| {
                                ui::movement_badge(ui, m.movement_type);
                            });
                            row.col(|ui| {
                                ui.label(
                                    ui::strong_text(&m.tool_code)
                                        .color(p.text_primary),
                                );
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(&m.tool_name).color(p.text_primary));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(route).color(p.text_primary));
                            });
                            row.col(|ui| {
                                let qty_str = if m.movement_type == MovementType::CentralAdjustment
                                    && m.quantity > 0
                                {
                                    format!("+{}", m.quantity)
                                } else {
                                    m.quantity.to_string()
                                };
                                ui.label(RichText::new(qty_str).strong().color(p.text_primary));
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(
                                        m.reference_request_id
                                            .map(|id| format!("#{}", id))
                                            .unwrap_or_else(|| "-".to_string()),
                                    )
                                    .color(p.text_secondary),
                                );
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(&m.notes).color(p.text_primary));
                            });
                        });
                    });
            });
        }
    });

    if ledger_filter_changed {
        app.reload_all();
    }

    if let Some(act) = action {
        match act {
            StorageAction::EditCentralStorage(cs) => {
                app.central_storage_modal = Some(CentralStorageModalState {
                    editing_id: Some(cs.id),
                    code: cs.code,
                    name: cs.name,
                    location_area: cs.location_area,
                });
            }
            StorageAction::DeleteCentralStorage(id, label) => {
                app.confirm_delete = Some(ConfirmDelete::CentralStorage { id, label });
            }
            StorageAction::EditWorkbench(wb) => {
                app.workbench_modal = Some(WorkbenchModalState {
                    editing_id: Some(wb.id),
                    code: wb.code,
                    name: wb.name,
                    location_area: wb.location_area,
                });
            }
            StorageAction::DeleteWorkbench(id, label) => {
                app.confirm_delete = Some(ConfirmDelete::Workbench { id, label });
            }
            StorageAction::SelectWorkbench(wb_id) => {
                app.selected_workbench_id = wb_id;
                app.reload_all();
            }
            StorageAction::EditWorkbenchItemPosition {
                workbench_id,
                workbench_code,
                tool_id,
                tool_code,
                current_position,
            } => {
                let (loc_code, drawer) =
                    if let Some(wp) = WorkbenchPosition::parse(&current_position) {
                        (wp.location, wp.drawer)
                    } else {
                        (workbench_code.clone(), 1)
                    };
                app.wb_position_modal = Some(WorkbenchPositionModalState {
                    workbench_id,
                    workbench_code,
                    tool_id,
                    tool_code,
                    loc_code,
                    drawer,
                });
            }
            StorageAction::ReturnItemToCentral {
                tool_id,
                workbench_id,
                qty,
                label,
            } => match app.db.move_workbench_to_central(
                tool_id,
                workbench_id,
                qty,
                "Returned to Central Storage",
            ) {
                Ok(()) => {
                    app.notify_ok(format!("Returned {} to Central Storage.", label));
                    app.reload_all();
                }
                Err(e) => app.notify_err(e),
            },
            StorageAction::PrepTransferFromBench {
                tool_id,
                workbench_id,
            } => {
                app.transfer_form.movement_type = MovementType::WorkbenchToCentral;
                app.transfer_form.tool_id = Some(tool_id);
                app.transfer_form.from_workbench_id = Some(workbench_id);
                app.transfer_form.quantity = 1;
            }
            StorageAction::ExecuteFormMovement => execute_transfer_form(app),
        }
    }

    render_central_storage_modal(app, ui.ctx());
    render_workbench_modal(app, ui.ctx());
    render_wb_position_modal(app, ui.ctx());
}

fn execute_transfer_form(app: &mut JigsToolsApp) {
    let Some(tool_id) = app.transfer_form.tool_id else {
        app.notify_err("Please select a tool.");
        return;
    };
    let qty = app.transfer_form.quantity;
    let notes = app.transfer_form.notes.clone();
    let dest_pos = if app.transfer_form.wb_drawer > 0 {
        WorkbenchPosition {
            location: app.transfer_form.wb_loc_code.clone(),
            drawer: app.transfer_form.wb_drawer,
        }
        .format_code()
    } else {
        String::new()
    };

    let res = match app.transfer_form.movement_type {
        MovementType::CentralToWorkbench => {
            let Some(to_wb) = app.transfer_form.to_workbench_id else {
                app.notify_err("Please select a destination workbench.");
                return;
            };
            app.db
                .move_central_to_workbench(tool_id, to_wb, qty, None, &dest_pos, &notes)
                .map(|_| "Transferred stock from Central Storage to Workbench.".to_string())
        }
        MovementType::WorkbenchToCentral => {
            let Some(from_wb) = app.transfer_form.from_workbench_id else {
                app.notify_err("Please select a source workbench.");
                return;
            };
            app.db
                .move_workbench_to_central(tool_id, from_wb, qty, &notes)
                .map(|_| "Returned stock from Workbench to Central Storage.".to_string())
        }
        MovementType::WorkbenchToWorkbench => {
            let (Some(from_wb), Some(to_wb)) = (
                app.transfer_form.from_workbench_id,
                app.transfer_form.to_workbench_id,
            ) else {
                app.notify_err("Please select both source and destination workbenches.");
                return;
            };
            app.db
                .move_workbench_to_workbench(tool_id, from_wb, to_wb, qty, &dest_pos, &notes)
                .map(|_| "Transferred stock between workbenches.".to_string())
        }
        MovementType::CentralRestock => {
            let new_cost = if app.transfer_form.update_cost_on_restock {
                match parse_dollars_to_cents(&app.transfer_form.unit_cost_str) {
                    Ok(c) => Some(c),
                    Err(e) => {
                        app.notify_err(e);
                        return;
                    }
                }
            } else {
                None
            };
            app.db
                .restock_central(tool_id, qty, new_cost, None, &notes)
                .map(|_| "Added restock quantity to Central Storage.".to_string())
        }
        MovementType::CentralAdjustment => app
            .db
            .adjust_central_stock(tool_id, app.transfer_form.new_central_qty, &notes)
            .map(|_| "Updated Central Storage cycle count.".to_string()),
    };

    match res {
        Ok(msg) => {
            app.transfer_form.notes.clear();
            app.notify_ok(msg);
            app.reload_all();
        }
        Err(e) => app.notify_err(e),
    }
}

fn render_workbench_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.workbench_modal.take() else {
        return;
    };

    let title = if modal.editing_id.is_some() {
        "Edit Workbench"
    } else {
        "New Workbench"
    };
    let mut keep_open = true;
    let mut save = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.set_min_width(400.0);
            egui::Grid::new("wb_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Workbench Code *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.code)
                            .hint_text("e.g. WSB001")
                            .desired_width(220.0),
                    );
                    ui.end_row();

                    ui.label("Workbench Name *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.name)
                            .hint_text("e.g. Assembly Bench 01")
                            .desired_width(220.0),
                    );
                    ui.end_row();

                    ui.label("Area / Line:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.location_area)
                            .hint_text("e.g. Line A - Station 1")
                            .desired_width(220.0),
                    );
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Save Workbench").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if save {
        match app.db.save_workbench(
            modal.editing_id,
            &modal.code,
            &modal.name,
            &modal.location_area,
        ) {
            Ok(id) => {
                app.selected_workbench_id = Some(id);
                app.notify_ok(format!("Workbench '{}' saved.", modal.code.trim()));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.workbench_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.workbench_modal = Some(modal);
    }
}

fn render_central_storage_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.central_storage_modal.take() else {
        return;
    };

    let title = if modal.editing_id.is_some() {
        "Edit Central Storage"
    } else {
        "New Central Storage"
    };
    let mut keep_open = true;
    let mut save = false;

    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let p = ui::palette(ui);
            ui.set_min_width(400.0);
            egui::Grid::new("cs_modal_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Storage Code *:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.code)
                            .hint_text("e.g. SCA050, SCA051")
                            .desired_width(220.0),
                    );
                    ui.end_row();

                    ui.label("Storage Name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.name)
                            .hint_text("e.g. Central Cabinet 050")
                            .desired_width(220.0),
                    );
                    ui.end_row();

                    ui.label("Area / Room:");
                    ui.add(
                        egui::TextEdit::singleline(&mut modal.location_area)
                            .hint_text("e.g. Tool Crib Room A")
                            .desired_width(220.0),
                    );
                    ui.end_row();
                });

            if modal.editing_id.is_some() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Renaming the code automatically updates linked tool coordinate prefixes.",
                    )
                    .size(12.5)
                    .color(p.text_secondary),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui::primary_button(ui, "Save Storage").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    keep_open = false;
                }
            });
        });

    if save {
        match app.db.save_central_storage(
            modal.editing_id,
            &modal.code,
            &modal.name,
            &modal.location_area,
        ) {
            Ok(_) => {
                app.notify_ok(format!(
                    "Central storage '{}' saved.",
                    modal.code.trim().to_ascii_uppercase()
                ));
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.central_storage_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.central_storage_modal = Some(modal);
    }
}

fn render_wb_position_modal(app: &mut JigsToolsApp, ctx: &egui::Context) {
    let Some(mut modal) = app.wb_position_modal.take() else {
        return;
    };

    let mut keep_open = true;
    let mut save = false;
    let mut clear = false;

    egui::Window::new(format!(
        "Set Workbench Position — {} @ {}",
        modal.tool_code, modal.workbench_code
    ))
    .collapsible(false)
    .resizable(false)
    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
    .show(ctx, |ui| {
        let p = ui::palette(ui);
        ui.set_min_width(360.0);
        ui.label(
            RichText::new("Workbench position uses Location-Drawer only (e.g. WSB001-02).")
                .size(13.0)
                .color(p.text_secondary),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Location:");
            ui.add(
                egui::TextEdit::singleline(&mut modal.loc_code)
                    .hint_text("WSB001")
                    .desired_width(100.0),
            );
            ui.label("Drawer:");
            ui.add(egui::DragValue::new(&mut modal.drawer).range(1..=99));
        });
        let wp = WorkbenchPosition {
            location: modal.loc_code.clone(),
            drawer: modal.drawer,
        };
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("{}  •  {}", wp.format_code(), wp.describe()))
                .color(p.accent_text)
                .strong(),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui::primary_button(ui, "Save Position").clicked() {
                save = true;
            }
            if ui::compact_button(ui, "Clear").clicked() {
                clear = true;
            }
            if ui.button("Cancel").clicked() {
                keep_open = false;
            }
        });
    });

    if save || clear {
        let new_pos = if clear {
            String::new()
        } else {
            WorkbenchPosition {
                location: modal.loc_code.clone(),
                drawer: modal.drawer,
            }
            .format_code()
        };
        match app
            .db
            .update_workbench_item_position(modal.workbench_id, modal.tool_id, &new_pos)
        {
            Ok(()) => {
                app.notify_ok(if new_pos.is_empty() {
                    format!("Cleared position for {}.", modal.tool_code)
                } else {
                    format!("Updated {} position to {}.", modal.tool_code, new_pos)
                });
                app.reload_all();
            }
            Err(e) => {
                app.notify_err(e);
                app.wb_position_modal = Some(modal);
            }
        }
    } else if keep_open {
        app.wb_position_modal = Some(modal);
    }
}
