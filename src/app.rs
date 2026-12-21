use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{self, Color32, RichText};

use crate::db::Database;
use crate::image_store::ImageStore;
use crate::label_printer::{today_label_date, LabelTab, ReturnLabelState, TextOnlyLabelState};
use crate::models::{
    cents_to_editable_string, format_cents, DashboardStats, MovementType, ProductModel,
    RequestKind, RequestPriority, StockMovement, Tool, ToolCategory, ToolFilter, ToolRequest,
    WorkStandard, Workbench, WorkbenchStockItem,
};
use crate::ui;
use crate::updater::{self, ReleaseInfo, UpdaterEvent, UpdaterUiState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModule {
    ToolsManagement,
    LabelPrinter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Dashboard,
    Catalog,
    Standards,
    Storage,
    Requests,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestTabFilter {
    All,
    Active,
    InternalTransfers,
    PurchaseRestock,
    Completed,
}

pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub created_at: Instant,
}

pub struct ToolModalState {
    pub editing_id: Option<i64>,
    /// Set when registering a brand-new tool while receiving a Purchase Request
    pub receive_request_id: Option<i64>,
    pub receive_notes: String,
    pub code: String,
    pub name: String,
    pub category: ToolCategory,
    pub description: String,
    pub image_path: Option<String>,
    pub unit_cost_str: String,
    pub central_qty: i64,
    pub central_location: String,
    pub min_central_qty: i64,
    /// Map of work_standard_id -> (selected, required_qty)
    pub ws_assignments: BTreeMap<i64, (bool, i64)>,
}

pub struct ModelModalState {
    pub editing_id: Option<i64>,
    pub code: String,
    pub name: String,
    pub description: String,
    pub ws_selected: BTreeMap<i64, bool>,
}

pub struct WorkStandardModalState {
    pub editing_id: Option<i64>,
    pub code: String,
    pub title: String,
    pub description: String,
    pub model_selected: BTreeMap<i64, bool>,
    pub tool_assignments: BTreeMap<i64, (bool, i64)>,
    pub tool_search: String,
}

pub struct WorkbenchModalState {
    pub editing_id: Option<i64>,
    pub code: String,
    pub name: String,
    pub location_area: String,
    pub default_model_id: Option<i64>,
}

pub struct TransferFormState {
    pub movement_type: MovementType,
    pub tool_id: Option<i64>,
    pub from_workbench_id: Option<i64>,
    pub to_workbench_id: Option<i64>,
    pub quantity: i64,
    pub new_central_qty: i64,
    pub unit_cost_str: String,
    pub update_cost_on_restock: bool,
    pub notes: String,
}

impl Default for TransferFormState {
    fn default() -> Self {
        Self {
            movement_type: MovementType::CentralToWorkbench,
            tool_id: None,
            from_workbench_id: None,
            to_workbench_id: None,
            quantity: 1,
            new_central_qty: 0,
            unit_cost_str: String::new(),
            update_cost_on_restock: false,
            notes: String::new(),
        }
    }
}

pub struct RequestModalState {
    pub kind: RequestKind,
    pub use_existing_tool: bool,
    pub tool_id: Option<i64>,
    pub new_tool_code: String,
    pub new_tool_name: String,
    pub workbench_id: Option<i64>,
    pub work_standard_id: Option<i64>,
    pub quantity: i64,
    pub estimated_cost_str: String,
    pub priority: RequestPriority,
    pub note: String,
}

pub struct ReceiveExistingModalState {
    pub request_id: i64,
    pub tool_code: String,
    pub tool_name: String,
    pub received_qty: i64,
    pub unit_cost_str: String,
    pub notes: String,
}

pub struct QuickRestockModalState {
    pub tool_id: i64,
    pub tool_code: String,
    pub tool_name: String,
    pub current_central_qty: i64,
    pub add_qty: i64,
    pub unit_cost_str: String,
    pub update_cost: bool,
    pub notes: String,
}

pub enum ConfirmDelete {
    Tool { id: i64, label: String },
    Model { id: i64, label: String },
    WorkStandard { id: i64, label: String },
    Workbench { id: i64, label: String },
}

pub struct JigsToolsApp {
    pub db: Database,
    pub images: ImageStore,
    pub app_data_dir: PathBuf,
    pub active_module: ActiveModule,
    pub active_tab: AppTab,
    pub ui_settings: ui::UiSettings,

    // Label Printer module state
    pub label_tab: LabelTab,
    pub return_label: ReturnLabelState,
    pub text_only_label: TextOnlyLabelState,
    pub quick_reasons: Vec<(i64, String)>,
    pub new_quick_reason_input: String,
    pub manage_quick_reasons: bool,

    // In-app GitHub Releases updater state (on-demand from Settings only)
    pub updater_state: UpdaterUiState,
    pub updater_rx: Option<Receiver<UpdaterEvent>>,
    pub updater_github_token: String,
    pub show_updater_token_config: bool,

    // Cached snapshots
    pub stats: DashboardStats,
    pub models: Vec<ProductModel>,
    pub work_standards: Vec<WorkStandard>,
    pub workbenches: Vec<Workbench>,
    pub all_tools: Vec<Tool>,
    pub filtered_tools: Vec<Tool>,
    pub low_stock_tools: Vec<Tool>,
    pub workbench_stock: Vec<WorkbenchStockItem>,
    pub movements: Vec<StockMovement>,
    pub requests: Vec<ToolRequest>,

    // Filters & selection
    pub catalog_filter: ToolFilter,
    pub selected_ws_id: Option<i64>,
    pub selected_workbench_id: Option<i64>,
    pub movement_filter_tool_id: Option<i64>,
    pub movement_filter_wb_id: Option<i64>,
    pub movement_filter_type: Option<MovementType>,
    pub requests_filter: RequestTabFilter,

    // Modals & forms
    pub tool_modal: Option<ToolModalState>,
    pub model_modal: Option<ModelModalState>,
    pub ws_modal: Option<WorkStandardModalState>,
    pub workbench_modal: Option<WorkbenchModalState>,
    pub transfer_form: TransferFormState,
    pub request_modal: Option<RequestModalState>,
    pub receive_existing_modal: Option<ReceiveExistingModalState>,
    pub quick_restock_modal: Option<QuickRestockModalState>,
    pub confirm_delete: Option<ConfirmDelete>,

    pub toast: Option<ToastMessage>,
}

impl JigsToolsApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        db: Database,
        images: ImageStore,
        app_data_dir: PathBuf,
    ) -> Self {
        let mut ui_settings = ui::UiSettings::default();
        if let Ok(Some(v)) = db.get_setting("ui_theme") {
            ui_settings.theme = ui::ThemeMode::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("ui_typeface") {
            ui_settings.typeface = ui::FontTypeface::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("ui_weight") {
            ui_settings.weight = ui::FontWeightMode::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("ui_font_scale") {
            if let Ok(parsed) = v.parse::<f32>() {
                ui_settings.font_scale = parsed.clamp(0.85, 1.35);
            }
        }
        ui::apply_ui_settings(&cc.egui_ctx, ui_settings);

        let mut return_label = ReturnLabelState::default();
        if let Ok(Some(tech)) = db.get_setting("label_last_technician") {
            return_label.technician = tech;
        }
        let updater_github_token = db
            .get_setting("updater_github_token")
            .ok()
            .flatten()
            .unwrap_or_default();

        let mut app = Self {
            db,
            images,
            app_data_dir,
            active_module: ActiveModule::ToolsManagement,
            active_tab: AppTab::Dashboard,
            ui_settings,
            label_tab: LabelTab::ReturnLabel,
            return_label,
            text_only_label: TextOnlyLabelState::default(),
            quick_reasons: Vec::new(),
            new_quick_reason_input: String::new(),
            manage_quick_reasons: false,
            updater_state: UpdaterUiState::Idle,
            updater_rx: None,
            updater_github_token,
            show_updater_token_config: false,
            stats: DashboardStats::default(),
            models: Vec::new(),
            work_standards: Vec::new(),
            workbenches: Vec::new(),
            all_tools: Vec::new(),
            filtered_tools: Vec::new(),
            low_stock_tools: Vec::new(),
            workbench_stock: Vec::new(),
            movements: Vec::new(),
            requests: Vec::new(),
            catalog_filter: ToolFilter::default(),
            selected_ws_id: None,
            selected_workbench_id: None,
            movement_filter_tool_id: None,
            movement_filter_wb_id: None,
            movement_filter_type: None,
            requests_filter: RequestTabFilter::Active,
            tool_modal: None,
            model_modal: None,
            ws_modal: None,
            workbench_modal: None,
            transfer_form: TransferFormState::default(),
            request_modal: None,
            receive_existing_modal: None,
            quick_restock_modal: None,
            confirm_delete: None,
            toast: None,
        };
        app.reload_all();
        app
    }

    pub fn save_and_apply_ui_settings(
        &mut self,
        ctx: &egui::Context,
        new_settings: ui::UiSettings,
    ) {
        self.ui_settings = new_settings;
        ui::apply_ui_settings(ctx, self.ui_settings);

        let persist_res = (|| -> anyhow::Result<()> {
            self.db
                .set_setting("ui_theme", self.ui_settings.theme.as_str())?;
            self.db
                .set_setting("ui_typeface", self.ui_settings.typeface.as_str())?;
            self.db
                .set_setting("ui_weight", self.ui_settings.weight.as_str())?;
            self.db.set_setting(
                "ui_font_scale",
                &format!("{:.2}", self.ui_settings.font_scale),
            )?;
            Ok(())
        })();

        if let Err(e) = persist_res {
            self.notify_err(format!("Failed to save settings: {}", e));
        }
    }

    pub fn trigger_update_check(&mut self, ctx: &egui::Context) {
        let token = if self.updater_github_token.trim().is_empty() {
            None
        } else {
            Some(self.updater_github_token.trim().to_string())
        };
        let (tx, rx) = mpsc::channel();
        self.updater_rx = Some(rx);
        self.updater_state = UpdaterUiState::Checking;
        updater::spawn_check_for_updates(token, tx, ctx.clone());
    }

    pub fn trigger_download_and_install(&mut self, ctx: &egui::Context, release: ReleaseInfo) {
        let token = if self.updater_github_token.trim().is_empty() {
            None
        } else {
            Some(self.updater_github_token.trim().to_string())
        };
        let total_bytes = release.exe_asset.size;
        let (tx, rx) = mpsc::channel();
        self.updater_rx = Some(rx);
        self.updater_state = UpdaterUiState::Downloading {
            release: release.clone(),
            downloaded_bytes: 0,
            total_bytes,
            status_text: "Preparing download...".to_string(),
        };
        updater::spawn_download_update(release, token, tx, ctx.clone());
    }

    pub fn save_updater_github_token(&mut self) {
        let trimmed = self.updater_github_token.trim().to_string();
        self.updater_github_token = trimmed.clone();
        match self.db.set_setting("updater_github_token", &trimmed) {
            Ok(()) => {
                if trimmed.is_empty() {
                    self.notify_ok("Cleared GitHub token.");
                } else {
                    self.notify_ok("Saved GitHub token locally in SQLite.");
                }
            }
            Err(e) => self.notify_err(format!("Failed to save GitHub token: {}", e)),
        }
    }

    fn poll_updater_events(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(ref rx) = self.updater_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }

        let mut clear_rx = false;
        for ev in events {
            match ev {
                UpdaterEvent::CheckFinished(Ok(None)) => {
                    let checked_at = Local::now().format("%H:%M:%S").to_string();
                    self.updater_state = UpdaterUiState::UpToDate { checked_at };
                    self.notify_ok(format!(
                        "Application is up to date (v{}).",
                        updater::CURRENT_VERSION
                    ));
                    clear_rx = true;
                }
                UpdaterEvent::CheckFinished(Ok(Some(info))) => {
                    let tag = info.tag_name.clone();
                    self.updater_state = UpdaterUiState::UpdateAvailable(info);
                    self.notify_ok(format!("New update available: {}", tag));
                    clear_rx = true;
                }
                UpdaterEvent::CheckFinished(Err(err)) => {
                    self.updater_state = UpdaterUiState::Error(err);
                    clear_rx = true;
                }
                UpdaterEvent::DownloadProgress {
                    downloaded_bytes,
                    total_bytes,
                    status_text,
                } => {
                    if let UpdaterUiState::Downloading {
                        downloaded_bytes: cur_dl,
                        total_bytes: cur_total,
                        status_text: cur_status,
                        ..
                    } = &mut self.updater_state
                    {
                        *cur_dl = downloaded_bytes;
                        if total_bytes > 0 {
                            *cur_total = total_bytes;
                        }
                        *cur_status = status_text;
                    }
                }
                UpdaterEvent::ReadyToRestart {
                    new_version,
                    staged_path,
                } => {
                    self.updater_state = UpdaterUiState::Installing {
                        version: new_version,
                    };
                    match updater::apply_staged_update_and_spawn_restart(
                        &staged_path,
                        &self.app_data_dir,
                    ) {
                        Ok(()) => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => {
                            self.updater_state =
                                UpdaterUiState::Error(format!("Failed to install update: {}", e));
                        }
                    }
                    clear_rx = true;
                }
                UpdaterEvent::InstallFailed(err) => {
                    self.updater_state = UpdaterUiState::Error(err);
                    clear_rx = true;
                }
            }
        }

        if clear_rx {
            self.updater_rx = None;
        }
    }

    pub fn notify_ok(&mut self, msg: impl Into<String>) {
        self.toast = Some(ToastMessage {
            text: msg.into(),
            is_error: false,
            created_at: Instant::now(),
        });
    }

    pub fn notify_err(&mut self, err: impl std::fmt::Display) {
        self.toast = Some(ToastMessage {
            text: format!("{}", err),
            is_error: true,
            created_at: Instant::now(),
        });
    }

    pub fn reload_all(&mut self) {
        if let Err(e) = self.try_reload_all() {
            self.notify_err(format!("Database refresh failed: {}", e));
        }
    }

    fn try_reload_all(&mut self) -> anyhow::Result<()> {
        self.stats = self.db.get_dashboard_stats()?;
        self.models = self.db.list_models()?;
        self.work_standards = self.db.list_work_standards()?;
        self.workbenches = self.db.list_workbenches()?;
        self.all_tools = self.db.list_tools(&ToolFilter::default())?;
        self.filtered_tools = self.db.list_tools(&self.catalog_filter)?;
        self.low_stock_tools = self.db.list_low_stock_tools()?;
        self.workbench_stock = self.db.list_workbench_stock(self.selected_workbench_id)?;
        self.movements = self.db.list_stock_movements(
            self.movement_filter_tool_id,
            self.movement_filter_wb_id,
            self.movement_filter_type,
            250,
        )?;
        self.requests = self.db.list_requests()?;
        self.quick_reasons = self.db.list_quick_reasons()?;

        // Keep selection defaults valid
        if self.selected_ws_id.is_none() || !self.work_standards.iter().any(|w| Some(w.id) == self.selected_ws_id) {
            self.selected_ws_id = self.work_standards.first().map(|w| w.id);
        }
        if let Some(wb_id) = self.selected_workbench_id {
            if !self.workbenches.iter().any(|w| w.id == wb_id) {
                self.selected_workbench_id = None;
                self.workbench_stock = self.db.list_workbench_stock(None)?;
            }
        }
        if self.transfer_form.tool_id.is_none() {
            self.transfer_form.tool_id = self.all_tools.first().map(|t| t.id);
        }
        if self.transfer_form.to_workbench_id.is_none() {
            self.transfer_form.to_workbench_id = self.workbenches.first().map(|w| w.id);
        }
        if self.transfer_form.from_workbench_id.is_none() {
            self.transfer_form.from_workbench_id = self.workbenches.first().map(|w| w.id);
        }

        Ok(())
    }

    pub fn open_new_tool_modal(&mut self) {
        let mut ws_assignments = BTreeMap::new();
        for ws in &self.work_standards {
            let preselected = self.catalog_filter.work_standard_id == Some(ws.id);
            ws_assignments.insert(ws.id, (preselected, 1));
        }
        self.tool_modal = Some(ToolModalState {
            editing_id: None,
            receive_request_id: None,
            receive_notes: String::new(),
            code: String::new(),
            name: String::new(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            unit_cost_str: "0.00".into(),
            central_qty: 1,
            central_location: String::new(),
            min_central_qty: 1,
            ws_assignments,
        });
    }

    pub fn open_edit_tool_modal(&mut self, tool: &Tool) {
        let mut ws_assignments = BTreeMap::new();
        for ws in &self.work_standards {
            if let Some(link) = tool
                .work_standards
                .iter()
                .find(|l| l.work_standard_id == ws.id)
            {
                ws_assignments.insert(ws.id, (true, link.required_qty));
            } else {
                ws_assignments.insert(ws.id, (false, 1));
            }
        }
        self.tool_modal = Some(ToolModalState {
            editing_id: Some(tool.id),
            receive_request_id: None,
            receive_notes: String::new(),
            code: tool.code.clone(),
            name: tool.name.clone(),
            category: tool.category,
            description: tool.description.clone(),
            image_path: tool.image_path.clone(),
            unit_cost_str: cents_to_editable_string(tool.unit_cost_cents),
            central_qty: tool.central_qty,
            central_location: tool.central_location.clone(),
            min_central_qty: tool.min_central_qty,
            ws_assignments,
        });
    }

    pub fn open_receive_new_tool_modal(&mut self, req: &ToolRequest) {
        let mut ws_assignments = BTreeMap::new();
        for ws in &self.work_standards {
            let preselected = req.work_standard_id == Some(ws.id);
            ws_assignments.insert(ws.id, (preselected, 1));
        }
        self.tool_modal = Some(ToolModalState {
            editing_id: None,
            receive_request_id: Some(req.id),
            receive_notes: format!("Received from purchase request #{}", req.id),
            code: req.new_tool_code.clone().unwrap_or_default(),
            name: req.new_tool_name.clone().unwrap_or_default(),
            category: ToolCategory::Jig,
            description: req.requester_note.clone(),
            image_path: None,
            unit_cost_str: cents_to_editable_string(req.estimated_unit_cost_cents),
            central_qty: req.quantity,
            central_location: String::new(),
            min_central_qty: 1,
            ws_assignments,
        });
    }

    pub fn open_request_modal(
        &mut self,
        kind: RequestKind,
        tool: Option<&Tool>,
        workbench_id: Option<i64>,
        suggested_qty: Option<i64>,
        priority: RequestPriority,
    ) {
        let selected_tool = tool.or_else(|| self.all_tools.first());
        let est_cost = selected_tool
            .map(|t| cents_to_editable_string(t.unit_cost_cents))
            .unwrap_or_else(|| "0.00".into());

        self.request_modal = Some(RequestModalState {
            kind,
            use_existing_tool: true,
            tool_id: selected_tool.map(|t| t.id),
            new_tool_code: String::new(),
            new_tool_name: String::new(),
            workbench_id: workbench_id.or_else(|| self.workbenches.first().map(|w| w.id)),
            work_standard_id: self.catalog_filter.work_standard_id,
            quantity: suggested_qty.unwrap_or(1).max(1),
            estimated_cost_str: est_cost,
            priority,
            note: String::new(),
        });
    }

    pub fn open_quick_restock(&mut self, tool: &Tool) {
        let suggested = (tool.min_central_qty * 2 - tool.central_qty).max(1);
        self.quick_restock_modal = Some(QuickRestockModalState {
            tool_id: tool.id,
            tool_code: tool.code.clone(),
            tool_name: tool.name.clone(),
            current_central_qty: tool.central_qty,
            add_qty: suggested,
            unit_cost_str: cents_to_editable_string(tool.unit_cost_cents),
            update_cost: false,
            notes: "Restock into Central Storage".into(),
        });
    }

    pub fn jump_to_transfer_central_to_bench(&mut self, tool: &Tool) {
        self.transfer_form.movement_type = MovementType::CentralToWorkbench;
        self.transfer_form.tool_id = Some(tool.id);
        self.transfer_form.quantity = 1;
        self.transfer_form.notes = String::new();
        if self.transfer_form.to_workbench_id.is_none() {
            self.transfer_form.to_workbench_id = self.workbenches.first().map(|w| w.id);
        }
        self.active_tab = AppTab::Storage;
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        let p = ui::palette_for(self.ui_settings.theme);

        egui::TopBottomPanel::top("top_bar")
            .exact_height(60.0)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_topbar)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        ui::strong_text("Jigs & Tools Management System")
                            .size(20.0 * self.ui_settings.font_scale)
                            .color(p.text_primary),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let alerts = self.stats.total_alert_count();
                        if alerts > 0 {
                            let (bg, fg) = if p.dark_mode {
                                (
                                    Color32::from_rgb(153, 27, 27),
                                    Color32::from_rgb(254, 226, 226),
                                )
                            } else {
                                (
                                    Color32::from_rgb(185, 28, 28),
                                    Color32::WHITE,
                                )
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("! {} Low Stock", alerts))
                                            .size(14.0)
                                            .color(fg)
                                            .strong(),
                                    )
                                    .fill(bg),
                                )
                                .clicked()
                            {
                                self.active_module = ActiveModule::ToolsManagement;
                                self.active_tab = AppTab::Dashboard;
                            }
                        }

                        if self.stats.pending_requests_count > 0 {
                            let (bg, fg) = if p.dark_mode {
                                (
                                    Color32::from_rgb(146, 64, 14),
                                    Color32::from_rgb(254, 243, 199),
                                )
                            } else {
                                (
                                    Color32::from_rgb(180, 83, 9),
                                    Color32::WHITE,
                                )
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "{} Active Requests",
                                            self.stats.pending_requests_count
                                        ))
                                        .size(14.0)
                                        .color(fg)
                                        .strong(),
                                    )
                                    .fill(bg),
                                )
                                .clicked()
                            {
                                self.active_module = ActiveModule::ToolsManagement;
                                self.active_tab = AppTab::Requests;
                            }
                        }

                        ui.separator();
                        ui.label(
                            ui::strong_text(format!(
                                "Total Value: {}",
                                format_cents(self.stats.total_value_cents)
                            ))
                            .color(p.success),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Central: {}  |  Benches: {}",
                                self.stats.central_units, self.stats.workbench_units
                            ))
                            .color(p.text_secondary),
                        );
                    });
                });
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = ui::palette_for(self.ui_settings.theme);

        egui::SidePanel::left("nav_sidebar")
            .exact_width(235.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_sidebar)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.label(
                    ui::strong_text("MODULES")
                        .size(12.5)
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);

                for (module, label) in [
                    (ActiveModule::ToolsManagement, "Tools Management"),
                    (ActiveModule::LabelPrinter, "Label Printer"),
                ] {
                    let selected = self.active_module == module;
                    let fill = if selected {
                        p.accent
                    } else if p.dark_mode {
                        Color32::from_rgb(39, 52, 73)
                    } else {
                        Color32::from_rgb(226, 232, 240)
                    };
                    let fg = if selected {
                        Color32::WHITE
                    } else {
                        p.text_primary
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.0],
                            egui::Button::new(ui::strong_text(label).size(14.5).color(fg))
                                .fill(fill)
                                .corner_radius(6.0),
                        )
                        .clicked()
                    {
                        self.active_module = module;
                        if self.active_tab == AppTab::Settings {
                            self.active_tab = AppTab::Dashboard;
                        }
                    }
                    ui.add_space(4.0);
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);

                match self.active_module {
                    ActiveModule::ToolsManagement => {
                        ui.label(
                            ui::strong_text("TOOLS NAVIGATION")
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                        ui.add_space(6.0);

                        let alert_count = self.stats.total_alert_count();
                        let req_count = self.stats.pending_requests_count;

                        let (alert_bg, alert_fg) = if p.dark_mode {
                            (
                                Color32::from_rgb(153, 27, 27),
                                Color32::from_rgb(254, 226, 226),
                            )
                        } else {
                            (
                                Color32::from_rgb(254, 226, 226),
                                Color32::from_rgb(153, 27, 27),
                            )
                        };
                        let (req_bg, req_fg) = if p.dark_mode {
                            (
                                Color32::from_rgb(146, 64, 14),
                                Color32::from_rgb(254, 243, 199),
                            )
                        } else {
                            (
                                Color32::from_rgb(254, 243, 199),
                                Color32::from_rgb(146, 64, 14),
                            )
                        };

                        let nav_items: &[(AppTab, &str, Option<(i64, Color32, Color32)>)] = &[
                            (
                                AppTab::Dashboard,
                                "Dashboard & Alerts",
                                if alert_count > 0 {
                                    Some((alert_count, alert_bg, alert_fg))
                                } else {
                                    None
                                },
                            ),
                            (AppTab::Catalog, "Tools Catalog", None),
                            (AppTab::Standards, "Models & Standards", None),
                            (AppTab::Storage, "Storage & Movements", None),
                            (
                                AppTab::Requests,
                                "Tool Requests",
                                if req_count > 0 {
                                    Some((req_count, req_bg, req_fg))
                                } else {
                                    None
                                },
                            ),
                            (AppTab::Settings, "Settings", None),
                        ];

                        for &(tab, label, badge_info) in nav_items {
                            let selected = self.active_tab == tab;
                            let fill = if selected { p.accent } else { Color32::TRANSPARENT };
                            let text_color = if selected {
                                Color32::WHITE
                            } else {
                                p.text_primary
                            };

                            let resp = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 9))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            ui::strong_text(label)
                                                .size(15.0)
                                                .color(text_color),
                                        );
                                        if let Some((count, bg, fg)) = badge_info {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui::badge(ui, &count.to_string(), bg, fg);
                                                },
                                            );
                                        }
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.clicked() {
                                self.active_tab = tab;
                            }
                            ui.add_space(4.0);
                        }

                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.label(
                            ui::strong_text("QUICK ACTIONS")
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                        ui.add_space(6.0);

                        if ui
                            .add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new("+ Add New Tool"),
                            )
                            .clicked()
                        {
                            self.open_new_tool_modal();
                        }

                        if ui
                            .add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new("+ Request Tool"),
                            )
                            .clicked()
                        {
                            self.open_request_modal(
                                RequestKind::InternalTransfer,
                                None,
                                None,
                                Some(1),
                                RequestPriority::Normal,
                            );
                        }

                        if ui
                            .add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new("Move Stock -> Bench"),
                            )
                            .clicked()
                        {
                            self.transfer_form.movement_type = MovementType::CentralToWorkbench;
                            self.active_tab = AppTab::Storage;
                        }
                    }
                    ActiveModule::LabelPrinter => {
                        ui.label(
                            ui::strong_text("LABEL PRINTER")
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                        ui.add_space(6.0);

                        let label_nav = [
                            (LabelTab::ReturnLabel, "Return Label (80x30)"),
                            (LabelTab::TextOnly, "Text Only Label"),
                        ];
                        for (ltab, label) in label_nav {
                            let selected =
                                self.active_tab != AppTab::Settings && self.label_tab == ltab;
                            let fill = if selected { p.accent } else { Color32::TRANSPARENT };
                            let text_color = if selected {
                                Color32::WHITE
                            } else {
                                p.text_primary
                            };
                            let resp = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(10, 9))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        ui::strong_text(label)
                                            .size(15.0)
                                            .color(text_color),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                self.label_tab = ltab;
                                self.active_tab = AppTab::Dashboard;
                            }
                            ui.add_space(4.0);
                        }

                        // Settings link in Label Printer mode too
                        let settings_sel = self.active_tab == AppTab::Settings;
                        let s_fill = if settings_sel {
                            p.accent
                        } else {
                            Color32::TRANSPARENT
                        };
                        let s_fg = if settings_sel {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        };
                        let s_resp = egui::Frame::new()
                            .fill(s_fill)
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(10, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    ui::strong_text("Settings")
                                        .size(15.0)
                                        .color(s_fg),
                                );
                            })
                            .response
                            .interact(egui::Sense::click());
                        if s_resp.clicked() {
                            self.active_tab = AppTab::Settings;
                        }

                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.label(
                            ui::strong_text("PRINT ACTIONS")
                                .size(12.5)
                                .color(p.text_secondary),
                        );
                        ui.add_space(6.0);

                        if ui
                            .add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new("Local Print (Browser)"),
                            )
                            .clicked()
                        {
                            ui::printer::trigger_local_print(self);
                        }

                        if ui
                            .add_sized(
                                [ui.available_width(), 34.0],
                                egui::Button::new("Reset Current Label"),
                            )
                            .clicked()
                        {
                            match self.label_tab {
                                LabelTab::ReturnLabel => {
                                    self.return_label.checks = [false; 7];
                                    self.return_label.reason.clear();
                                    self.return_label.date_str = today_label_date();
                                }
                                LabelTab::TextOnly => {
                                    self.text_only_label = TextOnlyLabelState::default();
                                }
                            }
                        }
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new("Local SQLite • Single-PC Mode")
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                });
            });
    }

    fn render_toast(&mut self, ctx: &egui::Context) {
        if let Some(ref toast) = self.toast {
            if toast.created_at.elapsed() > Duration::from_secs(6) {
                self.toast = None;
                return;
            }
            let p = ui::palette_for(self.ui_settings.theme);
            let (bg, border, fg) = if toast.is_error {
                if p.dark_mode {
                    (
                        Color32::from_rgb(127, 29, 29),
                        p.danger,
                        Color32::from_rgb(254, 226, 226),
                    )
                } else {
                    (
                        Color32::from_rgb(254, 226, 226),
                        p.danger,
                        Color32::from_rgb(153, 27, 27),
                    )
                }
            } else if p.dark_mode {
                (
                    Color32::from_rgb(20, 83, 45),
                    p.success,
                    Color32::from_rgb(220, 252, 231),
                )
            } else {
                (
                    Color32::from_rgb(220, 252, 231),
                    p.success,
                    Color32::from_rgb(22, 101, 52),
                )
            };

            let mut dismiss = false;
            egui::TopBottomPanel::bottom("toast_bar")
                .frame(
                    egui::Frame::new()
                        .fill(bg)
                        .stroke(egui::Stroke::new(1.5_f32, border))
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&toast.text).size(14.5).color(fg).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui::compact_button(ui, "Dismiss").clicked() {
                                dismiss = true;
                            }
                        });
                    });
                });
            if dismiss {
                self.toast = None;
            }
        }
    }

    fn render_shared_modals(&mut self, ctx: &egui::Context) {
        ui::catalog::render_tool_modal(self, ctx);
        ui::requests::render_request_modal(self, ctx);
        ui::requests::render_receive_existing_modal(self, ctx);
        ui::dashboard::render_quick_restock_modal(self, ctx);
        self.render_confirm_delete_modal(ctx);
    }

    fn render_confirm_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm_delete.take() else {
            return;
        };

        let label = match &confirm {
            ConfirmDelete::Tool { label, .. }
            | ConfirmDelete::Model { label, .. }
            | ConfirmDelete::WorkStandard { label, .. }
            | ConfirmDelete::Workbench { label, .. } => label.clone(),
        };

        let mut keep_open = true;
        let mut confirmed = false;

        egui::Window::new("Confirm Deletion")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let p = ui::palette(ui);
                ui.set_min_width(360.0);
                ui.label(
                    RichText::new(format!("Are you sure you want to delete {}?", label))
                        .strong()
                        .color(p.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("This action cannot be undone.")
                        .size(13.5)
                        .color(p.text_secondary),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Delete").color(Color32::WHITE).strong())
                                .fill(Color32::from_rgb(185, 28, 28)),
                        )
                        .clicked()
                    {
                        confirmed = true;
                        keep_open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep_open = false;
                    }
                });
            });

        if confirmed {
            let res = match confirm {
                ConfirmDelete::Tool { id, .. } => self.db.delete_tool(id),
                ConfirmDelete::Model { id, .. } => self.db.delete_model(id),
                ConfirmDelete::WorkStandard { id, .. } => self.db.delete_work_standard(id),
                ConfirmDelete::Workbench { id, .. } => self.db.delete_workbench(id),
            };
            match res {
                Ok(()) => {
                    self.notify_ok(format!("Deleted {}", label));
                    self.reload_all();
                }
                Err(e) => self.notify_err(e),
            }
        } else if keep_open {
            self.confirm_delete = Some(confirm);
        }
    }
}

impl eframe::App for JigsToolsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_updater_events(ctx);
        self.render_top_bar(ctx);
        self.render_sidebar(ctx);
        self.render_toast(ctx);

        let p = ui::palette_for(self.ui_settings.theme);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                if self.active_module == ActiveModule::LabelPrinter
                    && self.active_tab != AppTab::Settings
                {
                    ui::printer::render(self, ui);
                } else {
                    match self.active_tab {
                        AppTab::Dashboard => ui::dashboard::render(self, ui),
                        AppTab::Catalog => ui::catalog::render(self, ui),
                        AppTab::Standards => ui::standards::render(self, ui),
                        AppTab::Storage => ui::storage::render(self, ui),
                        AppTab::Requests => ui::requests::render(self, ui),
                        AppTab::Settings => ui::settings::render(self, ui),
                    }
                }
            });

        self.render_shared_modals(ctx);
    }
}
