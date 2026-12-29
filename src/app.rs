use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{self, Color32, RichText};

use crate::db::Database;
use crate::excel_io::{self, ParsedToolImport};
use crate::image_store::ImageStore;
use crate::label_printer::{
    list_installed_windows_printers, JigLabelState, LabelFontFamily, LabelFontWeight,
    LabelLineThickness, LabelTab, PositionLabelState, PositionTier, ReturnLabelFontSettings,
    ReturnLabelState, TextOnlyLabelState, MAX_PTOUCH_LENGTH_MM, MAX_PTOUCH_TAPE_MM,
    MIN_PTOUCH_LENGTH_MM, MIN_PTOUCH_TAPE_MM,
};
use crate::models::{
    cents_to_editable_string, format_comma_list, CentralPosition, CentralStorage, DashboardStats,
    MovementType, RequestKind, RequestPriority, StockMovement, Tool, ToolCategory, ToolFilter,
    ToolRequest, Workbench, WorkbenchStockItem,
};
use crate::ui;
use crate::updater::{self, ReleaseInfo, UpdaterEvent, UpdaterUiState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModule {
    ToolsManagement,
    LabelPrinter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnabledModules {
    pub tools_management: bool,
    pub label_printer: bool,
}

impl Default for EnabledModules {
    fn default() -> Self {
        Self {
            tools_management: true,
            label_printer: true,
        }
    }
}

impl EnabledModules {
    pub fn both_enabled(&self) -> bool {
        self.tools_management && self.label_printer
    }

    pub fn ensure_at_least_one(&mut self) {
        if !self.tools_management && !self.label_printer {
            self.tools_management = true;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Dashboard,
    Catalog,
    Storage,
    Requests,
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
    pub image_paths: Vec<String>,
    pub original_image_paths: Vec<String>,
    pub selected_image_idx: usize,
    pub unit_cost_str: String,
    pub central_qty: i64,
    pub central_location: String,
    pub use_structured_location: bool,
    pub loc_code: String,
    pub loc_drawer: u32,
    pub loc_column: u32,
    pub loc_line: u32,
    pub min_central_qty: i64,
    pub work_standards_text: String,
    pub models_text: String,
    pub open_in_printer_after_save: bool,
}

pub struct ImportModalState {
    pub file_path: Option<PathBuf>,
    pub parsed: Option<ParsedToolImport>,
    pub error: Option<String>,
    pub auto_link_images: bool,
    pub auto_generate_exjig: bool,
}

pub struct WorkbenchModalState {
    pub editing_id: Option<i64>,
    pub code: String,
    pub name: String,
    pub location_area: String,
}

pub struct CentralStorageModalState {
    pub editing_id: Option<i64>,
    pub code: String,
    pub name: String,
    pub location_area: String,
}

pub struct WorkbenchPositionModalState {
    pub workbench_id: i64,
    pub workbench_code: String,
    pub tool_id: i64,
    pub tool_code: String,
    pub loc_code: String,
    pub drawer: u32,
}

pub struct TransferFormState {
    pub movement_type: MovementType,
    pub tool_id: Option<i64>,
    pub from_workbench_id: Option<i64>,
    pub to_workbench_id: Option<i64>,
    pub wb_loc_code: String,
    pub wb_drawer: u32,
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
            wb_loc_code: String::new(),
            wb_drawer: 0,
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
    Workbench { id: i64, label: String },
    CentralStorage { id: i64, label: String },
}

pub struct ImageGalleryModalState {
    pub tool_code: String,
    pub tool_name: String,
    pub images: Vec<String>,
    pub current_idx: usize,
}

pub struct JigsToolsApp {
    pub db: Database,
    pub images: ImageStore,
    pub app_data_dir: PathBuf,
    pub enabled_modules: EnabledModules,
    pub active_module: ActiveModule,
    pub active_tab: AppTab,
    pub viewing_settings: bool,
    pub ui_settings: ui::UiSettings,

    // Label Printer module state
    pub label_tab: LabelTab,
    pub return_label: ReturnLabelState,
    pub return_label_font: ReturnLabelFontSettings,
    pub jig_label: JigLabelState,
    pub position_label: PositionLabelState,
    pub text_only_label: TextOnlyLabelState,
    pub printer_name_return: Option<String>,
    pub printer_name_jig: Option<String>,
    pub installed_printers: Vec<String>,
    pub printers_loaded: bool,
    pub jig_catalog_search: String,
    pub pos_catalog_search: String,
    pub quick_reasons: Vec<(i64, String)>,
    pub new_quick_reason_input: String,
    pub manage_quick_reasons: bool,
    pub show_print_preview_modal: bool,
    pub print_preview_zoom: f32,

    // In-app GitHub Releases updater state (on-demand from Settings only)
    pub updater_state: UpdaterUiState,
    pub updater_rx: Option<Receiver<UpdaterEvent>>,
    pub updater_github_token: String,
    pub show_updater_token_config: bool,

    // Cached snapshots
    pub stats: DashboardStats,
    pub central_storages: Vec<CentralStorage>,
    pub workbenches: Vec<Workbench>,
    pub all_tools: Vec<Tool>,
    pub filtered_tools: Vec<Tool>,
    pub low_stock_tools: Vec<Tool>,
    pub workbench_stock: Vec<WorkbenchStockItem>,
    pub movements: Vec<StockMovement>,
    pub requests: Vec<ToolRequest>,

    // Filters & selection
    pub catalog_filter: ToolFilter,
    pub selected_workbench_id: Option<i64>,
    pub movement_filter_tool_id: Option<i64>,
    pub movement_filter_wb_id: Option<i64>,
    pub movement_filter_type: Option<MovementType>,
    pub requests_filter: RequestTabFilter,

    // Modals & forms
    pub tool_modal: Option<ToolModalState>,
    pub import_modal: Option<ImportModalState>,
    pub central_storage_modal: Option<CentralStorageModalState>,
    pub workbench_modal: Option<WorkbenchModalState>,
    pub wb_position_modal: Option<WorkbenchPositionModalState>,
    pub transfer_form: TransferFormState,
    pub request_modal: Option<RequestModalState>,
    pub receive_existing_modal: Option<ReceiveExistingModalState>,
    pub quick_restock_modal: Option<QuickRestockModalState>,
    pub confirm_delete: Option<ConfirmDelete>,
    pub image_gallery_modal: Option<ImageGalleryModalState>,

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
        let mut return_label_font = ReturnLabelFontSettings::default();
        if let Ok(Some(v)) = db.get_setting("label_font_family") {
            return_label_font.font_family = LabelFontFamily::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("label_font_weight") {
            return_label_font.weight = LabelFontWeight::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("label_font_scale") {
            if let Ok(parsed) = v.parse::<f32>() {
                return_label_font.size_scale = parsed.clamp(0.80, 1.30);
            }
        }
        if let Ok(Some(v)) = db.get_setting("label_line_thickness") {
            return_label_font.line_thickness = LabelLineThickness::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("label_zebra_boost") {
            return_label_font.zebra_boost = v != "false";
        }
        let mut jig_label = JigLabelState::default();
        if let Ok(Some(v)) = db.get_setting("jig_label_font_family") {
            jig_label.font_family = LabelFontFamily::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_font_weight") {
            jig_label.weight = LabelFontWeight::from_str(&v);
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_font_scale") {
            if let Ok(parsed) = v.parse::<f32>() {
                jig_label.size_scale = parsed.clamp(0.80, 1.30);
            }
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_rotate_90") {
            jig_label.rotate_90 = v == "true";
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_show_qr") {
            jig_label.show_qr = v != "false";
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_tape_mm") {
            if let Ok(parsed) = v.parse::<f32>() {
                if parsed.is_finite() {
                    jig_label.tape_height_mm =
                        parsed.clamp(MIN_PTOUCH_TAPE_MM, MAX_PTOUCH_TAPE_MM);
                }
            }
        }
        if let Ok(Some(v)) = db.get_setting("jig_label_length_mm") {
            if let Ok(parsed) = v.parse::<f32>() {
                if parsed.is_finite() {
                    jig_label.label_length_mm =
                        parsed.clamp(MIN_PTOUCH_LENGTH_MM, MAX_PTOUCH_LENGTH_MM);
                }
            }
        }
        let printer_name_return = db
            .get_setting("printer_name_return")
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let printer_name_jig = db
            .get_setting("printer_name_jig")
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let updater_github_token = db
            .get_setting("updater_github_token")
            .ok()
            .flatten()
            .unwrap_or_default();

        let mut enabled_modules = EnabledModules::default();
        if let Ok(Some(v)) = db.get_setting("module_tools_enabled") {
            enabled_modules.tools_management = v != "false";
        }
        if let Ok(Some(v)) = db.get_setting("module_printer_enabled") {
            enabled_modules.label_printer = v != "false";
        }
        enabled_modules.ensure_at_least_one();

        let mut active_module = match db
            .get_setting("last_active_module")
            .ok()
            .flatten()
            .as_deref()
        {
            Some("printer") => ActiveModule::LabelPrinter,
            _ => ActiveModule::ToolsManagement,
        };
        if !enabled_modules.tools_management {
            active_module = ActiveModule::LabelPrinter;
        } else if !enabled_modules.label_printer {
            active_module = ActiveModule::ToolsManagement;
        }

        let mut app = Self {
            db,
            images,
            app_data_dir,
            enabled_modules,
            active_module,
            active_tab: AppTab::Dashboard,
            viewing_settings: false,
            ui_settings,
            label_tab: LabelTab::ReturnLabel,
            return_label,
            return_label_font,
            jig_label,
            position_label: PositionLabelState::default(),
            text_only_label: TextOnlyLabelState::default(),
            printer_name_return,
            printer_name_jig,
            installed_printers: Vec::new(),
            printers_loaded: false,
            jig_catalog_search: String::new(),
            pos_catalog_search: String::new(),
            quick_reasons: Vec::new(),
            new_quick_reason_input: String::new(),
            manage_quick_reasons: false,
            show_print_preview_modal: false,
            print_preview_zoom: 1.25,
            updater_state: UpdaterUiState::Idle,
            updater_rx: None,
            updater_github_token,
            show_updater_token_config: false,
            stats: DashboardStats::default(),
            central_storages: Vec::new(),
            workbenches: Vec::new(),
            all_tools: Vec::new(),
            filtered_tools: Vec::new(),
            low_stock_tools: Vec::new(),
            workbench_stock: Vec::new(),
            movements: Vec::new(),
            requests: Vec::new(),
            catalog_filter: ToolFilter::default(),
            selected_workbench_id: None,
            movement_filter_tool_id: None,
            movement_filter_wb_id: None,
            movement_filter_type: None,
            requests_filter: RequestTabFilter::Active,
            tool_modal: None,
            import_modal: None,
            central_storage_modal: None,
            workbench_modal: None,
            wb_position_modal: None,
            transfer_form: TransferFormState::default(),
            request_modal: None,
            receive_existing_modal: None,
            quick_restock_modal: None,
            confirm_delete: None,
            image_gallery_modal: None,
            toast: None,
        };
        app.reload_all();
        app
    }

    pub fn refresh_installed_printers(&mut self) {
        self.installed_printers = list_installed_windows_printers();
        self.printers_loaded = true;
    }

    pub fn set_printer_name_return(&mut self, name: Option<String>) {
        let cleaned = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self.printer_name_return = cleaned.clone();
        let _ = self
            .db
            .set_setting("printer_name_return", cleaned.as_deref().unwrap_or(""));
    }

    pub fn set_printer_name_jig(&mut self, name: Option<String>) {
        let cleaned = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self.printer_name_jig = cleaned.clone();
        let _ = self
            .db
            .set_setting("printer_name_jig", cleaned.as_deref().unwrap_or(""));
    }

    pub fn save_jig_label_settings(&mut self) {
        let _ = self
            .db
            .set_setting("jig_label_font_family", self.jig_label.font_family.as_str());
        let _ = self
            .db
            .set_setting("jig_label_font_weight", self.jig_label.weight.as_str());
        let _ = self.db.set_setting(
            "jig_label_font_scale",
            &format!("{:.2}", self.jig_label.size_scale),
        );
        let _ = self.db.set_setting(
            "jig_label_rotate_90",
            if self.jig_label.rotate_90 {
                "true"
            } else {
                "false"
            },
        );
        let _ = self.db.set_setting(
            "jig_label_show_qr",
            if self.jig_label.show_qr {
                "true"
            } else {
                "false"
            },
        );
        let _ = self.db.set_setting(
            "jig_label_tape_mm",
            &format!("{:.1}", self.jig_label.clamped_tape_mm()),
        );
        let _ = self.db.set_setting(
            "jig_label_length_mm",
            &format!("{:.1}", self.jig_label.clamped_length_mm()),
        );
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

    pub fn save_return_label_font_settings(&mut self) {
        let f = self.return_label_font;
        let persist_res = (|| -> anyhow::Result<()> {
            self.db
                .set_setting("label_font_family", f.font_family.as_str())?;
            self.db
                .set_setting("label_font_weight", f.weight.as_str())?;
            self.db
                .set_setting("label_font_scale", &format!("{:.2}", f.size_scale))?;
            self.db
                .set_setting("label_line_thickness", f.line_thickness.as_str())?;
            self.db.set_setting(
                "label_zebra_boost",
                if f.zebra_boost { "true" } else { "false" },
            )?;
            Ok(())
        })();

        if let Err(e) = persist_res {
            self.notify_err(format!("Failed to save label font settings: {}", e));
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
        self.central_storages = self.db.list_central_storages()?;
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
        if self.transfer_form.wb_loc_code.trim().is_empty() {
            if let Some(wb) = self
                .transfer_form
                .to_workbench_id
                .and_then(|id| self.workbenches.iter().find(|w| w.id == id))
            {
                self.transfer_form.wb_loc_code = wb.code.clone();
            }
        }
        if self.transfer_form.from_workbench_id.is_none() {
            self.transfer_form.from_workbench_id = self.workbenches.first().map(|w| w.id);
        }

        Ok(())
    }

    pub fn open_new_tool_modal(&mut self) {
        let work_standards_text = self
            .catalog_filter
            .work_standard
            .specific_code()
            .unwrap_or("")
            .to_string();
        let models_text = self.catalog_filter.model.clone().unwrap_or_default();
        let default_loc = self
            .central_storages
            .first()
            .map(|c| c.code.clone())
            .unwrap_or_else(|| "SCA050".to_string());
        self.tool_modal = Some(ToolModalState {
            editing_id: None,
            receive_request_id: None,
            receive_notes: String::new(),
            code: String::new(),
            name: String::new(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_paths: Vec::new(),
            original_image_paths: Vec::new(),
            selected_image_idx: 0,
            unit_cost_str: "0.00".into(),
            central_qty: 1,
            central_location: String::new(),
            use_structured_location: true,
            loc_code: default_loc,
            loc_drawer: 1,
            loc_column: 1,
            loc_line: 1,
            min_central_qty: 1,
            work_standards_text,
            models_text,
            open_in_printer_after_save: false,
        });
    }

    pub fn next_exjig_code(&self) -> String {
        self.db
            .peek_next_exjig_code()
            .unwrap_or_else(|_| "EXJIG001".to_string())
    }

    pub fn open_new_exjig_modal(&mut self) {
        self.open_new_tool_modal();
        let next_code = self.next_exjig_code();
        let open_printer = self.enabled_modules.label_printer;
        if let Some(ref mut modal) = self.tool_modal {
            modal.code = next_code;
            modal.category = ToolCategory::Jig;
            modal.central_qty = 1;
            modal.open_in_printer_after_save = open_printer;
        }
    }

    pub fn jump_to_label_for_tool(&mut self, code: &str, name: &str, central_location: &str) {
        self.jig_label.code = code.to_string();
        self.jig_label.name = name.to_string();
        self.position_label.code = code.to_string();
        self.position_label.name = name.to_string();
        if let Some(cp) = CentralPosition::parse(central_location) {
            self.position_label.tier = PositionTier::Central;
            self.position_label.location = cp.location;
            self.position_label.drawer = cp.drawer;
            self.position_label.column = cp.column;
            self.position_label.line = cp.line;
            self.label_tab = LabelTab::PositionLabel;
        } else {
            self.label_tab = LabelTab::JigLabel;
        }
        if self.enabled_modules.label_printer {
            self.viewing_settings = false;
            self.active_module = ActiveModule::LabelPrinter;
        }
    }

    pub fn open_edit_tool_modal(&mut self, tool: &Tool) {
        let default_loc = self
            .central_storages
            .first()
            .map(|c| c.code.clone())
            .unwrap_or_else(|| "SCA050".to_string());
        let (use_structured_location, loc_code, loc_drawer, loc_column, loc_line) =
            if let Some(cp) = CentralPosition::parse(&tool.central_location) {
                (true, cp.location, cp.drawer, cp.column, cp.line)
            } else {
                (false, default_loc, 1, 1, 1)
            };
        self.tool_modal = Some(ToolModalState {
            editing_id: Some(tool.id),
            receive_request_id: None,
            receive_notes: String::new(),
            code: tool.code.clone(),
            name: tool.name.clone(),
            category: tool.category,
            description: tool.description.clone(),
            image_paths: tool.image_paths.clone(),
            original_image_paths: tool.image_paths.clone(),
            selected_image_idx: 0,
            unit_cost_str: cents_to_editable_string(tool.unit_cost_cents),
            central_qty: tool.central_qty,
            central_location: tool.central_location.clone(),
            use_structured_location,
            loc_code,
            loc_drawer,
            loc_column,
            loc_line,
            min_central_qty: tool.min_central_qty,
            work_standards_text: format_comma_list(&tool.work_standards),
            models_text: format_comma_list(&tool.models),
            open_in_printer_after_save: false,
        });
    }

    pub fn open_receive_new_tool_modal(&mut self, req: &ToolRequest) {
        let default_loc = self
            .central_storages
            .first()
            .map(|c| c.code.clone())
            .unwrap_or_else(|| "SCA050".to_string());
        self.tool_modal = Some(ToolModalState {
            editing_id: None,
            receive_request_id: Some(req.id),
            receive_notes: format!("Received from purchase request #{}", req.id),
            code: req.new_tool_code.clone().unwrap_or_default(),
            name: req.new_tool_name.clone().unwrap_or_default(),
            category: ToolCategory::Jig,
            description: req.requester_note.clone(),
            image_paths: Vec::new(),
            original_image_paths: Vec::new(),
            selected_image_idx: 0,
            unit_cost_str: cents_to_editable_string(req.estimated_unit_cost_cents),
            central_qty: req.quantity,
            central_location: String::new(),
            use_structured_location: true,
            loc_code: default_loc,
            loc_drawer: 1,
            loc_column: 1,
            loc_line: 1,
            min_central_qty: 1,
            work_standards_text: String::new(),
            models_text: String::new(),
            open_in_printer_after_save: false,
        });
    }

    pub fn find_default_tooltable_xlsx(&self) -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(parent) = self.app_data_dir.parent() {
            candidates.push(parent.join("tooltable").join("tooltable.xlsx"));
            candidates.push(parent.join("tooltable.xlsx"));
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("tooltable").join("tooltable.xlsx"));
            candidates.push(cwd.join("tooltable.xlsx"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    pub fn open_import_modal(&mut self) {
        let mut state = ImportModalState {
            file_path: None,
            parsed: None,
            error: None,
            auto_link_images: true,
            auto_generate_exjig: true,
        };
        if let Some(default_path) = self.find_default_tooltable_xlsx() {
            let start_seq = self.db.peek_next_exjig_seq().ok();
            match excel_io::parse_tool_table_file_with_options(&default_path, start_seq) {
                Ok(parsed) => {
                    state.file_path = Some(default_path);
                    state.parsed = Some(parsed);
                }
                Err(e) => {
                    state.file_path = Some(default_path);
                    state.error = Some(e.to_string());
                }
            }
        }
        self.import_modal = Some(state);
    }

    pub fn load_import_preview(&mut self, path: PathBuf) {
        let (auto_link, auto_exjig) = self
            .import_modal
            .as_ref()
            .map(|m| (m.auto_link_images, m.auto_generate_exjig))
            .unwrap_or((true, true));
        let start_seq = if auto_exjig {
            self.db.peek_next_exjig_seq().ok()
        } else {
            None
        };
        match excel_io::parse_tool_table_file_with_options(&path, start_seq) {
            Ok(parsed) => {
                self.import_modal = Some(ImportModalState {
                    file_path: Some(path),
                    parsed: Some(parsed),
                    error: None,
                    auto_link_images: auto_link,
                    auto_generate_exjig: auto_exjig,
                });
            }
            Err(e) => {
                self.import_modal = Some(ImportModalState {
                    file_path: Some(path),
                    parsed: None,
                    error: Some(e.to_string()),
                    auto_link_images: auto_link,
                    auto_generate_exjig: auto_exjig,
                });
            }
        }
    }

    pub fn execute_import(&mut self, parsed: &ParsedToolImport, auto_link_images: bool) {
        match self.db.import_tool_rows(&parsed.rows) {
            Ok(summary) => {
                let mut linked_imgs = 0usize;
                if auto_link_images {
                    if let Ok(all_tools) = self.db.list_tools(&ToolFilter::default()) {
                        let scan_input: Vec<(i64, String, Vec<String>)> = all_tools
                            .iter()
                            .map(|t| (t.id, t.code.clone(), t.image_paths.clone()))
                            .collect();
                        if let Ok(updates) = self.images.scan_matching_files_for_tools(&scan_input)
                        {
                            for (tool_id, updated_list) in updates {
                                let prev_len = all_tools
                                    .iter()
                                    .find(|t| t.id == tool_id)
                                    .map(|t| t.image_paths.len())
                                    .unwrap_or(0);
                                if self.db.set_tool_images(tool_id, &updated_list).is_ok() {
                                    linked_imgs += updated_list.len().saturating_sub(prev_len);
                                }
                            }
                        }
                    }
                }
                self.reload_all();
                let img_note = if linked_imgs > 0 {
                    format!(", {} image(s) linked", linked_imgs)
                } else {
                    String::new()
                };
                self.notify_ok(format!(
                    "Imported {}: {} new tool(s), {} updated{}.",
                    parsed.sheet_name,
                    summary.tools_created,
                    summary.tools_updated,
                    img_note
                ));
            }
            Err(e) => self.notify_err(format!("Excel import failed: {}", e)),
        }
    }

    pub fn export_filtered_tools_csv(&mut self) {
        if self.filtered_tools.is_empty() {
            self.notify_err("No filtered tools to export.");
            return;
        }
        let date_tag = Local::now().format("%Y-%m-%d").to_string();
        let default_name = format!("filtered_tools_{}.csv", date_tag);
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export Filtered Tools as CSV")
            .add_filter("CSV (Comma delimited)", &["csv"])
            .set_file_name(&default_name)
            .save_file()
        else {
            return;
        };

        match excel_io::export_filtered_tools_csv(&path, &self.filtered_tools) {
            Ok(()) => {
                self.notify_ok(format!(
                    "Exported {} tool(s) to {}",
                    self.filtered_tools.len(),
                    path.display()
                ));
            }
            Err(e) => self.notify_err(format!("CSV export failed: {}", e)),
        }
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

    pub fn set_enabled_modules(&mut self, mut next: EnabledModules) {
        if !next.tools_management && !next.label_printer {
            next.ensure_at_least_one();
        }
        self.enabled_modules = next;
        if !next.tools_management {
            self.active_module = ActiveModule::LabelPrinter;
        } else if !next.label_printer {
            self.active_module = ActiveModule::ToolsManagement;
        }

        let persist_res = (|| -> anyhow::Result<()> {
            self.db.set_setting(
                "module_tools_enabled",
                if next.tools_management { "true" } else { "false" },
            )?;
            self.db.set_setting(
                "module_printer_enabled",
                if next.label_printer { "true" } else { "false" },
            )?;
            let active_str = match self.active_module {
                ActiveModule::ToolsManagement => "tools",
                ActiveModule::LabelPrinter => "printer",
            };
            self.db.set_setting("last_active_module", active_str)?;
            Ok(())
        })();

        if let Err(e) = persist_res {
            self.notify_err(format!("Failed to save module settings: {}", e));
        }
    }

    pub fn jump_to_transfer_central_to_bench(&mut self, tool: &Tool) {
        self.transfer_form.movement_type = MovementType::CentralToWorkbench;
        self.transfer_form.tool_id = Some(tool.id);
        self.transfer_form.quantity = 1;
        self.transfer_form.notes = String::new();
        if self.transfer_form.to_workbench_id.is_none() {
            self.transfer_form.to_workbench_id = self.workbenches.first().map(|w| w.id);
        }
        if self.transfer_form.wb_loc_code.trim().is_empty() {
            if let Some(wb) = self
                .transfer_form
                .to_workbench_id
                .and_then(|id| self.workbenches.iter().find(|w| w.id == id))
            {
                self.transfer_form.wb_loc_code = wb.code.clone();
            }
        }
        self.viewing_settings = false;
        self.active_tab = AppTab::Storage;
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = ui::palette_for(self.ui_settings.theme);

        egui::SidePanel::left("nav_sidebar")
            .exact_width(210.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_sidebar)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                // Compact App Header
                ui.horizontal(|ui| {
                    ui.label(
                        ui::strong_text("Jigs & Tools")
                            .size(18.5)
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui::code_badge(ui, &format!("v{}", updater::CURRENT_VERSION));
                    });
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                // Module Switcher (hidden automatically in single-module mode)
                if self.enabled_modules.both_enabled() {
                    ui.label(
                        ui::strong_text("MODULES")
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                    ui.add_space(5.0);

                    for (module, label) in [
                        (ActiveModule::ToolsManagement, "Tools Management"),
                        (ActiveModule::LabelPrinter, "Label Printer"),
                    ] {
                        let is_current = self.active_module == module;
                        let is_active = !self.viewing_settings && is_current;
                        let fill = if is_active {
                            p.accent
                        } else if p.dark_mode {
                            Color32::from_rgb(39, 52, 73)
                        } else {
                            Color32::from_rgb(226, 232, 240)
                        };
                        let fg = if is_active {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        };
                        let stroke = if is_current && self.viewing_settings {
                            egui::Stroke::new(1.5_f32, p.accent)
                        } else {
                            egui::Stroke::NONE
                        };
                        if ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(ui::strong_text(label).size(14.0).color(fg))
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(6.0),
                            )
                            .clicked()
                        {
                            self.active_module = module;
                            self.viewing_settings = false;
                            let active_str = match module {
                                ActiveModule::ToolsManagement => "tools",
                                ActiveModule::LabelPrinter => "printer",
                            };
                            let _ = self.db.set_setting("last_active_module", active_str);
                        }
                        ui.add_space(4.0);
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                }

                // Main Navigation (contextual to the active module)
                match self.active_module {
                    ActiveModule::ToolsManagement if self.enabled_modules.tools_management => {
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
                                "Dashboard",
                                if alert_count > 0 {
                                    Some((alert_count, alert_bg, alert_fg))
                                } else {
                                    None
                                },
                            ),
                            (AppTab::Catalog, "Catalog", None),
                            (AppTab::Storage, "Storage", None),
                            (
                                AppTab::Requests,
                                "Requests",
                                if req_count > 0 {
                                    Some((req_count, req_bg, req_fg))
                                } else {
                                    None
                                },
                            ),
                        ];

                        for &(tab, label, badge_info) in nav_items {
                            let selected = !self.viewing_settings && self.active_tab == tab;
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
                                                .size(14.5)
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
                                self.viewing_settings = false;
                            }
                            ui.add_space(4.0);
                        }
                    }
                    ActiveModule::LabelPrinter if !self.enabled_modules.both_enabled() => {
                        let selected = !self.viewing_settings;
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
                                    ui::strong_text("Label Printer")
                                        .size(14.5)
                                        .color(text_color),
                                );
                            })
                            .response
                            .interact(egui::Sense::click());
                        if resp.clicked() {
                            self.viewing_settings = false;
                        }
                    }
                    _ => {}
                }

                // Bottom-pinned Global Settings button (single instance across all modes)
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let s_fill = if self.viewing_settings {
                        p.accent
                    } else {
                        Color32::TRANSPARENT
                    };
                    let s_fg = if self.viewing_settings {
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
                            ui.label(ui::strong_text("Settings").size(14.5).color(s_fg));
                        })
                        .response
                        .interact(egui::Sense::click());
                    if s_resp.clicked() {
                        self.viewing_settings = !self.viewing_settings;
                    }
                    ui.add_space(6.0);
                    ui.separator();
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

    pub fn open_image_gallery(&mut self, tool: &Tool, start_idx: usize) {
        if tool.image_paths.is_empty() {
            return;
        }
        self.image_gallery_modal = Some(ImageGalleryModalState {
            tool_code: tool.code.clone(),
            tool_name: tool.name.clone(),
            images: tool.image_paths.clone(),
            current_idx: start_idx.min(tool.image_paths.len() - 1),
        });
    }

    fn render_shared_modals(&mut self, ctx: &egui::Context) {
        ui::catalog::render_tool_modal(self, ctx);
        ui::catalog::render_import_modal(self, ctx);
        ui::requests::render_request_modal(self, ctx);
        ui::requests::render_receive_existing_modal(self, ctx);
        ui::dashboard::render_quick_restock_modal(self, ctx);
        ui::printer::render_print_preview_modal(self, ctx);
        self.render_image_gallery_modal(ctx);
        self.render_confirm_delete_modal(ctx);
    }

    fn render_image_gallery_modal(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.image_gallery_modal.take() else {
            return;
        };
        if modal.images.is_empty() {
            return;
        }
        if modal.current_idx >= modal.images.len() {
            modal.current_idx = modal.images.len() - 1;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) && modal.current_idx > 0 {
            modal.current_idx -= 1;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight))
            && modal.current_idx + 1 < modal.images.len()
        {
            modal.current_idx += 1;
        }
        let mut keep_open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut open_folder = false;

        let title = format!("{} — {} (Images)", modal.tool_code, modal.tool_name);
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let p = ui::palette(ui);
                let cur_name = modal.images[modal.current_idx].clone();

                ui.horizontal(|ui| {
                    ui.label(
                        ui::strong_text(format!(
                            "Photo {} of {}",
                            modal.current_idx + 1,
                            modal.images.len()
                        ))
                        .size(14.0)
                        .color(p.text_primary),
                    );
                    ui.label(
                        RichText::new(format!("•  {}", cur_name))
                            .size(13.5)
                            .color(p.accent_text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::compact_button(ui, "Open Images Folder").clicked() {
                            open_folder = true;
                        }
                    });
                });

                ui.add_space(8.0);

                // Large image frame
                let box_w = 700.0;
                let box_h = 440.0;
                egui::Frame::new()
                    .fill(p.bg_subcard)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(box_w, box_h));
                        ui.centered_and_justified(|ui| {
                            if let Some(tex) = self.images.get_texture(ui.ctx(), &cur_name) {
                                let ts = tex.size_vec2();
                                let scale = (box_w / ts.x).min(box_h / ts.y);
                                let draw_sz = ts * scale;
                                ui.add(egui::Image::new((tex.id(), draw_sz)).corner_radius(4.0));
                            } else {
                                ui.label(
                                    RichText::new(format!("File not found: {}", cur_name))
                                        .color(p.danger),
                                );
                            }
                        });
                    });

                ui.add_space(8.0);

                // Navigation + thumbnail strip
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            modal.current_idx > 0,
                            egui::Button::new("< Prev"),
                        )
                        .clicked()
                    {
                        modal.current_idx -= 1;
                    }
                    if ui
                        .add_enabled(
                            modal.current_idx + 1 < modal.images.len(),
                            egui::Button::new("Next >"),
                        )
                        .clicked()
                    {
                        modal.current_idx += 1;
                    }

                    ui.separator();

                    egui::ScrollArea::horizontal()
                        .id_salt("gallery_thumb_strip")
                        .max_width(450.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (idx, fname) in modal.images.iter().enumerate() {
                                    let selected = idx == modal.current_idx;
                                    let border = if selected { p.accent } else { p.border };
                                    let stroke_w = if selected { 2.0_f32 } else { 1.0_f32 };
                                    let resp = egui::Frame::new()
                                        .stroke(egui::Stroke::new(stroke_w, border))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::same(2))
                                        .show(ui, |ui| {
                                            self.images.show_thumbnail(ui, Some(fname), 44.0);
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    if resp.clicked() {
                                        modal.current_idx = idx;
                                    }
                                }
                            });
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::compact_button(ui, "Close").clicked() {
                            keep_open = false;
                        }
                    });
                });
            });

        if open_folder {
            if let Err(e) = self.images.open_folder_in_explorer() {
                self.notify_err(e);
            }
        }
        if keep_open {
            self.image_gallery_modal = Some(modal);
        }
    }

    fn render_confirm_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm_delete.take() else {
            return;
        };

        let label = match &confirm {
            ConfirmDelete::Tool { label, .. }
            | ConfirmDelete::Workbench { label, .. }
            | ConfirmDelete::CentralStorage { label, .. } => label.clone(),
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
            let mut deleted_tool_images: Option<Vec<String>> = None;
            let res = match confirm {
                ConfirmDelete::Tool { id, .. } => {
                    let imgs = self.db.get_tool_images(id).unwrap_or_default();
                    let r = self.db.delete_tool(id);
                    if r.is_ok() {
                        deleted_tool_images = Some(imgs);
                    }
                    r
                }
                ConfirmDelete::Workbench { id, .. } => self.db.delete_workbench(id),
                ConfirmDelete::CentralStorage { id, .. } => self.db.delete_central_storage(id),
            };
            match res {
                Ok(()) => {
                    if let Some(imgs) = deleted_tool_images {
                        self.images.delete_images(&imgs);
                    }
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
                if self.viewing_settings {
                    ui::settings::render(self, ui);
                } else {
                    match self.active_module {
                        ActiveModule::ToolsManagement => match self.active_tab {
                            AppTab::Dashboard => ui::dashboard::render(self, ui),
                            AppTab::Catalog => ui::catalog::render(self, ui),
                            AppTab::Storage => ui::storage::render(self, ui),
                            AppTab::Requests => ui::requests::render(self, ui),
                        },
                        ActiveModule::LabelPrinter => ui::printer::render(self, ui),
                    }
                }
            });

        self.render_shared_modals(ctx);
    }
}
