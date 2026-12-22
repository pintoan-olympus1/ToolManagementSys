pub mod catalog;
pub mod dashboard;
pub mod printer;
pub mod requests;
pub mod settings;
pub mod standards;
pub mod storage;

use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle};

use crate::models::{AlertLevel, MovementType, RequestKind, RequestPriority, RequestStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontTypeface {
    SegoeUi,
    Verdana,
    Arial,
    Tahoma,
    Calibri,
}

impl FontTypeface {
    pub const ALL: &'static [FontTypeface] = &[
        FontTypeface::SegoeUi,
        FontTypeface::Verdana,
        FontTypeface::Arial,
        FontTypeface::Tahoma,
        FontTypeface::Calibri,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            FontTypeface::SegoeUi => "Segoe UI",
            FontTypeface::Verdana => "Verdana",
            FontTypeface::Arial => "Arial",
            FontTypeface::Tahoma => "Tahoma",
            FontTypeface::Calibri => "Calibri",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            FontTypeface::SegoeUi => "segoe_ui",
            FontTypeface::Verdana => "verdana",
            FontTypeface::Arial => "arial",
            FontTypeface::Tahoma => "tahoma",
            FontTypeface::Calibri => "calibri",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "verdana" => FontTypeface::Verdana,
            "arial" => FontTypeface::Arial,
            "tahoma" => FontTypeface::Tahoma,
            "calibri" => FontTypeface::Calibri,
            _ => FontTypeface::SegoeUi,
        }
    }

    fn font_candidates(&self) -> (&'static [&'static str], &'static [&'static str], &'static [&'static str]) {
        match self {
            FontTypeface::SegoeUi => (
                &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"],
                &[r"C:\Windows\Fonts\seguisb.ttf", r"C:\Windows\Fonts\tahomabd.ttf", r"C:\Windows\Fonts\arial.ttf"],
                &[r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\tahomabd.ttf"],
            ),
            FontTypeface::Verdana => (
                &[r"C:\Windows\Fonts\verdana.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
                &[r"C:\Windows\Fonts\verdana.ttf", r"C:\Windows\Fonts\seguisb.ttf"],
                &[r"C:\Windows\Fonts\verdanab.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
            ),
            FontTypeface::Arial => (
                &[r"C:\Windows\Fonts\arial.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
                &[r"C:\Windows\Fonts\arial.ttf", r"C:\Windows\Fonts\seguisb.ttf"],
                &[r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
            ),
            FontTypeface::Tahoma => (
                &[r"C:\Windows\Fonts\tahoma.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
                &[r"C:\Windows\Fonts\tahoma.ttf", r"C:\Windows\Fonts\seguisb.ttf"],
                &[r"C:\Windows\Fonts\tahomabd.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
            ),
            FontTypeface::Calibri => (
                &[r"C:\Windows\Fonts\calibri.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
                &[r"C:\Windows\Fonts\calibri.ttf", r"C:\Windows\Fonts\seguisb.ttf"],
                &[r"C:\Windows\Fonts\calibrib.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeightMode {
    Semibold,
    Bold,
    Regular,
}

impl FontWeightMode {
    pub const ALL: &'static [FontWeightMode] = &[
        FontWeightMode::Semibold,
        FontWeightMode::Bold,
        FontWeightMode::Regular,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            FontWeightMode::Semibold => "Semibold",
            FontWeightMode::Bold => "Bold",
            FontWeightMode::Regular => "Regular",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            FontWeightMode::Semibold => "semibold",
            FontWeightMode::Bold => "bold",
            FontWeightMode::Regular => "regular",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "bold" => FontWeightMode::Bold,
            "regular" => FontWeightMode::Regular,
            _ => FontWeightMode::Semibold,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSettings {
    pub theme: ThemeMode,
    pub typeface: FontTypeface,
    pub weight: FontWeightMode,
    pub font_scale: f32,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            typeface: FontTypeface::SegoeUi,
            weight: FontWeightMode::Semibold,
            font_scale: 1.0,
        }
    }
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("Bold".into())
}

pub fn heavy_family() -> FontFamily {
    FontFamily::Name("Heavy".into())
}

pub fn strong_text(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold_family()).strong()
}

fn load_system_font(candidates: &[&str]) -> Option<Arc<FontData>> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(Arc::new(FontData::from_owned(bytes)));
        }
    }
    None
}

pub fn install_fonts(ctx: &egui::Context, typeface: FontTypeface, weight: FontWeightMode) {
    let mut fonts = FontDefinitions::default();
    let (reg_cands, semi_cands, bold_cands) = typeface.font_candidates();

    let mut has_semibold = false;
    let mut has_bold = false;
    let mut has_regular = false;

    if let Some(data) = load_system_font(semi_cands) {
        fonts.font_data.insert("win_semibold".to_owned(), data);
        has_semibold = true;
    }

    if let Some(data) = load_system_font(bold_cands) {
        fonts.font_data.insert("win_bold".to_owned(), data);
        has_bold = true;
    }

    if let Some(data) = load_system_font(reg_cands) {
        fonts.font_data.insert("win_regular".to_owned(), data);
        has_regular = true;
    }

    if let Some(data) = load_system_font(&[
        r"C:\Windows\Fonts\consolab.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ]) {
        fonts.font_data.insert("win_mono".to_owned(), data);
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "win_mono".to_owned());
    }

    let base_fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut bold_chain = base_fallbacks.clone();
    if has_bold {
        bold_chain.insert(0, "win_bold".to_owned());
    } else if has_semibold {
        bold_chain.insert(0, "win_semibold".to_owned());
    }
    fonts.families.insert(bold_family(), bold_chain);

    let mut heavy_chain = base_fallbacks.clone();
    if let Some(data) = load_system_font(&[
        r"C:\Windows\Fonts\ariblk.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\arialbd.ttf",
    ]) {
        fonts.font_data.insert("win_heavy".to_owned(), data);
        heavy_chain.insert(0, "win_heavy".to_owned());
    } else if has_bold {
        heavy_chain.insert(0, "win_bold".to_owned());
    } else if has_semibold {
        heavy_chain.insert(0, "win_semibold".to_owned());
    }
    fonts.families.insert(heavy_family(), heavy_chain);

    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    match weight {
        FontWeightMode::Semibold => {
            if has_semibold {
                prop.insert(0, "win_semibold".to_owned());
            } else if has_bold {
                prop.insert(0, "win_bold".to_owned());
            } else if has_regular {
                prop.insert(0, "win_regular".to_owned());
            }
        }
        FontWeightMode::Bold => {
            if has_bold {
                prop.insert(0, "win_bold".to_owned());
            } else if has_semibold {
                prop.insert(0, "win_semibold".to_owned());
            }
        }
        FontWeightMode::Regular => {
            if has_regular {
                prop.insert(0, "win_regular".to_owned());
            } else if has_semibold {
                prop.insert(0, "win_semibold".to_owned());
            }
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_ui_settings(ctx: &egui::Context, settings: UiSettings) {
    install_fonts(ctx, settings.typeface, settings.weight);
    apply_theme(ctx, settings.theme, settings.font_scale);
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark_mode: bool,
    pub bg_panel: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_subcard: Color32,
    pub bg_selected: Color32,
    pub bg_input: Color32,
    pub bg_stripe: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

pub fn palette_for(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Light => Palette {
            dark_mode: false,
            bg_panel: Color32::from_rgb(238, 242, 246),
            bg_sidebar: Color32::from_rgb(248, 250, 252),
            bg_card: Color32::from_rgb(255, 255, 255),
            bg_subcard: Color32::from_rgb(248, 250, 252),
            bg_selected: Color32::from_rgb(219, 234, 254),
            bg_input: Color32::from_rgb(255, 255, 255),
            bg_stripe: Color32::from_rgb(241, 245, 249),
            border: Color32::from_rgb(203, 213, 225),
            border_strong: Color32::from_rgb(148, 163, 184),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_secondary: Color32::from_rgb(51, 65, 85),
            accent: Color32::from_rgb(29, 78, 216),
            accent_text: Color32::from_rgb(29, 78, 216),
            success: Color32::from_rgb(21, 128, 61),
            warning: Color32::from_rgb(180, 83, 9),
            danger: Color32::from_rgb(185, 28, 28),
        },
        ThemeMode::Dark => Palette {
            dark_mode: true,
            bg_panel: Color32::from_rgb(15, 23, 42),
            bg_sidebar: Color32::from_rgb(21, 30, 50),
            bg_card: Color32::from_rgb(30, 41, 59),
            bg_subcard: Color32::from_rgb(39, 52, 73),
            bg_selected: Color32::from_rgb(30, 58, 138),
            bg_input: Color32::from_rgb(15, 23, 42),
            bg_stripe: Color32::from_rgb(36, 48, 68),
            border: Color32::from_rgb(71, 85, 105),
            border_strong: Color32::from_rgb(100, 116, 139),
            text_primary: Color32::from_rgb(248, 250, 252),
            text_secondary: Color32::from_rgb(203, 213, 225),
            accent: Color32::from_rgb(37, 99, 235),
            accent_text: Color32::from_rgb(147, 197, 253),
            success: Color32::from_rgb(74, 222, 128),
            warning: Color32::from_rgb(251, 191, 36),
            danger: Color32::from_rgb(248, 113, 113),
        },
    }
}

pub fn palette(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode {
        palette_for(ThemeMode::Dark)
    } else {
        palette_for(ThemeMode::Light)
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode, font_scale: f32) {
    let p = palette_for(mode);
    let scale = font_scale.clamp(0.85, 1.35);

    let mut style = (*ctx.style()).clone();
    let mut visuals = if p.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = p.bg_panel;
    visuals.window_fill = p.bg_card;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_stripe;
    visuals.hyperlink_color = p.accent_text;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.danger;

    let (btn_inactive, btn_hovered, btn_active) = if p.dark_mode {
        (
            Color32::from_rgb(51, 65, 85),
            Color32::from_rgb(71, 85, 105),
            Color32::from_rgb(30, 58, 138),
        )
    } else {
        (
            Color32::from_rgb(226, 232, 240),
            Color32::from_rgb(203, 213, 225),
            Color32::from_rgb(191, 219, 254),
        )
    };

    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_subcard;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);

    visuals.widgets.inactive.bg_fill = btn_inactive;
    visuals.widgets.inactive.weak_bg_fill = btn_inactive;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.3_f32, p.text_primary);

    visuals.widgets.hovered.bg_fill = btn_hovered;
    visuals.widgets.hovered.weak_bg_fill = btn_hovered;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, p.text_primary);

    visuals.widgets.active.bg_fill = btn_active;
    visuals.widgets.active.weak_bg_fill = btn_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, p.text_primary);

    visuals.widgets.open.bg_fill = btn_hovered;
    visuals.widgets.open.weak_bg_fill = btn_hovered;
    visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, p.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.5_f32, p.text_primary);

    visuals.selection = if p.dark_mode {
        egui::style::Selection {
            bg_fill: Color32::from_rgb(37, 99, 235),
            stroke: Stroke::new(1.5_f32, Color32::WHITE),
        }
    } else {
        egui::style::Selection {
            bg_fill: Color32::from_rgb(219, 234, 254),
            stroke: Stroke::new(1.5_f32, Color32::from_rgb(29, 78, 216)),
        }
    };

    style.visuals = visuals;

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0 * scale, bold_family()),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(15.0 * scale, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.5 * scale, bold_family()),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(14.0 * scale, FontFamily::Monospace),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(13.0 * scale, FontFamily::Proportional),
    );

    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.interact_size.y = 30.0 * scale.max(0.95);

    ctx.set_style(style);
}

pub fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let p = palette(ui);
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
}

pub fn subcard_frame(ui: &egui::Ui, selected: bool) -> egui::Frame {
    let p = palette(ui);
    let border = if selected { p.accent } else { p.border };
    let fill = if selected { p.bg_selected } else { p.bg_subcard };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
}

pub fn highlight_frame(border: Color32, fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.5_f32, border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
}

pub fn compact_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let p = palette(ui);
    let (fill, stroke) = if p.dark_mode {
        (Color32::from_rgb(51, 65, 85), p.border_strong)
    } else {
        (Color32::from_rgb(241, 245, 249), p.border_strong)
    };
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(13.5)
                .family(bold_family())
                .color(p.text_primary)
                .strong(),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke)),
    )
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let p = palette(ui);
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .family(bold_family())
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(p.accent),
    )
}

pub fn success_compact_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(13.5)
                .family(bold_family())
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(Color32::from_rgb(21, 128, 61)),
    )
}

pub fn primary_compact_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let p = palette(ui);
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(13.5)
                .family(bold_family())
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(p.accent),
    )
}

pub fn danger_compact_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let p = palette(ui);
    let (bg, fg, border) = if p.dark_mode {
        (
            Color32::from_rgb(127, 29, 29),
            Color32::from_rgb(254, 226, 226),
            Color32::from_rgb(220, 38, 38),
        )
    } else {
        (
            Color32::from_rgb(254, 226, 226),
            Color32::from_rgb(153, 27, 27),
            Color32::from_rgb(248, 113, 113),
        )
    };
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(13.5)
                .family(bold_family())
                .color(fg)
                .strong(),
        )
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border)),
    )
}

pub fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(12.5)
                    .family(bold_family())
                    .color(fg)
                    .strong(),
            );
        });
}

fn semantic_danger_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(127, 29, 29), Color32::from_rgb(254, 226, 226))
    } else {
        (Color32::from_rgb(254, 226, 226), Color32::from_rgb(153, 27, 27))
    }
}

fn semantic_warning_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(120, 53, 15), Color32::from_rgb(254, 243, 199))
    } else {
        (Color32::from_rgb(254, 243, 199), Color32::from_rgb(146, 64, 14))
    }
}

fn semantic_success_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(20, 83, 45), Color32::from_rgb(220, 252, 231))
    } else {
        (Color32::from_rgb(220, 252, 231), Color32::from_rgb(22, 101, 52))
    }
}

fn semantic_info_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(30, 58, 138), Color32::from_rgb(219, 234, 254))
    } else {
        (Color32::from_rgb(219, 234, 254), Color32::from_rgb(30, 64, 175))
    }
}

fn semantic_purple_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(88, 28, 135), Color32::from_rgb(243, 232, 255))
    } else {
        (Color32::from_rgb(243, 232, 255), Color32::from_rgb(107, 33, 168))
    }
}

fn semantic_teal_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(17, 94, 89), Color32::from_rgb(204, 251, 241))
    } else {
        (Color32::from_rgb(204, 251, 241), Color32::from_rgb(17, 94, 89))
    }
}

fn semantic_neutral_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(51, 65, 85), Color32::from_rgb(226, 232, 240))
    } else {
        (Color32::from_rgb(226, 232, 240), Color32::from_rgb(30, 41, 59))
    }
}

pub fn code_badge(ui: &mut egui::Ui, text: &str) {
    let (bg, fg) = semantic_info_colors(ui.visuals().dark_mode);
    badge(ui, text, bg, fg);
}

pub fn neutral_badge(ui: &mut egui::Ui, text: &str) {
    let (bg, fg) = semantic_neutral_colors(ui.visuals().dark_mode);
    badge(ui, text, bg, fg);
}

pub fn request_kind_badge(ui: &mut egui::Ui, kind: RequestKind) {
    let dark = ui.visuals().dark_mode;
    let (bg, fg) = match kind {
        RequestKind::InternalTransfer => semantic_info_colors(dark),
        RequestKind::PurchaseRestock => semantic_purple_colors(dark),
    };
    badge(ui, kind.label(), bg, fg);
}

pub fn alert_badge(ui: &mut egui::Ui, alert: Option<AlertLevel>) {
    let dark = ui.visuals().dark_mode;
    let (text, (bg, fg)) = match alert {
        Some(AlertLevel::OutOfStock) => ("OUT OF STOCK", semantic_danger_colors(dark)),
        Some(AlertLevel::LowStock) => ("LOW STOCK", semantic_warning_colors(dark)),
        None => ("IN STOCK", semantic_success_colors(dark)),
    };
    badge(ui, text, bg, fg);
}

pub fn priority_badge(ui: &mut egui::Ui, priority: RequestPriority) {
    let dark = ui.visuals().dark_mode;
    let (bg, fg) = match priority {
        RequestPriority::Urgent => semantic_danger_colors(dark),
        RequestPriority::High => semantic_warning_colors(dark),
        RequestPriority::Normal => semantic_info_colors(dark),
        RequestPriority::Low => semantic_neutral_colors(dark),
    };
    badge(ui, priority.as_str(), bg, fg);
}

pub fn status_badge(ui: &mut egui::Ui, status: RequestStatus) {
    let dark = ui.visuals().dark_mode;
    let (bg, fg) = match status {
        RequestStatus::Pending => semantic_warning_colors(dark),
        RequestStatus::Ordered => semantic_info_colors(dark),
        RequestStatus::Fulfilled | RequestStatus::Received => semantic_success_colors(dark),
        RequestStatus::Cancelled => semantic_neutral_colors(dark),
    };
    badge(ui, status.as_str(), bg, fg);
}

pub fn movement_badge(ui: &mut egui::Ui, mt: MovementType) {
    let dark = ui.visuals().dark_mode;
    let (bg, fg) = match mt {
        MovementType::CentralToWorkbench => semantic_info_colors(dark),
        MovementType::WorkbenchToCentral => semantic_teal_colors(dark),
        MovementType::WorkbenchToWorkbench => semantic_purple_colors(dark),
        MovementType::CentralRestock => semantic_success_colors(dark),
        MovementType::CentralAdjustment => semantic_warning_colors(dark),
    };
    badge(ui, mt.label(), bg, fg);
}
