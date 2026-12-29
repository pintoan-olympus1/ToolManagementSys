use anyhow::Result;
use chrono::Local;

pub const DEFAULT_QUICK_REASONS: &[&str] = &[
    "Requotation",
    "Incorrectly delivered item",
    "Mistake in the technician's order",
    "Redo",
    "Rework",
    "Return Unrepaired",
    "Middle to Major",
    "Major to Middle",
    "Major to Major",
    "Duplicate in picking",
    "NC",
    "Replacement Parts - BCU",
    "Middle/Minor repair Not disassembled",
    "Redo Workshop",
    "Empty Bags",
    "CCD Refurbishment",
];

pub const RETURN_CHECKBOX_LABELS: [&str; 7] =
    ["Sub", "Final", "NS", "SP", "Middle", "Minor", "EL"];

pub fn today_label_date() -> String {
    Local::now().format("%Y-%b-%d").to_string()
}

use crate::models::{CentralPosition, WorkbenchPosition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTab {
    ReturnLabel,
    JigLabel,
    PositionLabel,
    TextOnly,
}

pub const DEFAULT_PTOUCH_TAPE_MM: f32 = 18.0;
pub const DEFAULT_PTOUCH_LENGTH_MM: f32 = 35.0;
pub const MIN_PTOUCH_TAPE_MM: f32 = 6.0;
pub const MAX_PTOUCH_TAPE_MM: f32 = 60.0;
pub const MIN_PTOUCH_LENGTH_MM: f32 = 15.0;
pub const MAX_PTOUCH_LENGTH_MM: f32 = 150.0;

pub fn format_mm_value(mm: f32) -> String {
    if (mm - mm.round()).abs() < 0.05 {
        format!("{}", mm.round() as i32)
    } else {
        format!("{:.1}", mm)
    }
}

impl LabelTab {
    pub fn is_ptouch(self) -> bool {
        matches!(self, LabelTab::JigLabel | LabelTab::PositionLabel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionTier {
    Central,
    Workbench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionQrMode {
    ToolReference,
    PositionCode,
    ReferenceAndPosition,
}

impl PositionQrMode {
    pub const ALL: &'static [PositionQrMode] = &[
        PositionQrMode::ToolReference,
        PositionQrMode::PositionCode,
        PositionQrMode::ReferenceAndPosition,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PositionQrMode::ToolReference => "Tool Reference",
            PositionQrMode::PositionCode => "Position Coordinate",
            PositionQrMode::ReferenceAndPosition => "Reference | Position",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PositionLabelState {
    pub tier: PositionTier,
    pub code: String,
    pub name: String,
    pub location: String,
    pub drawer: u32,
    pub column: u32,
    pub line: u32,
    pub qr_mode: PositionQrMode,
}

impl Default for PositionLabelState {
    fn default() -> Self {
        Self {
            tier: PositionTier::Central,
            code: "JC4081".to_string(),
            name: "Spirale / Coil Pipe".to_string(),
            location: "SCA050".to_string(),
            drawer: 1,
            column: 2,
            line: 5,
            qr_mode: PositionQrMode::ToolReference,
        }
    }
}

impl PositionLabelState {
    pub fn formatted_position(&self) -> String {
        match self.tier {
            PositionTier::Central => CentralPosition {
                location: self.location.clone(),
                drawer: self.drawer.max(1),
                column: self.column.max(1),
                line: self.line.max(1),
            }
            .format_code(),
            PositionTier::Workbench => WorkbenchPosition {
                location: self.location.clone(),
                drawer: self.drawer.max(1),
            }
            .format_code(),
        }
    }

    pub fn describe_position(&self) -> String {
        match self.tier {
            PositionTier::Central => CentralPosition {
                location: self.location.clone(),
                drawer: self.drawer.max(1),
                column: self.column.max(1),
                line: self.line.max(1),
            }
            .describe(),
            PositionTier::Workbench => WorkbenchPosition {
                location: self.location.clone(),
                drawer: self.drawer.max(1),
            }
            .describe(),
        }
    }

    pub fn qr_payload(&self) -> String {
        let code = self.code.trim();
        let pos = self.formatted_position();
        match self.qr_mode {
            PositionQrMode::ToolReference => {
                if !code.is_empty() {
                    code.to_string()
                } else {
                    pos
                }
            }
            PositionQrMode::PositionCode => {
                if !pos.is_empty() {
                    pos
                } else {
                    code.to_string()
                }
            }
            PositionQrMode::ReferenceAndPosition => match (!code.is_empty(), !pos.is_empty()) {
                (true, true) => format!("{}|{}", code, pos),
                (true, false) => code.to_string(),
                (false, _) => pos,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintOutcome {
    SentToPrinter {
        copies: u16,
        printer_name: Option<String>,
        driver_size_warning: Option<String>,
    },
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelPrintRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub fn mm_to_px(mm: f32, dpi: i32) -> i32 {
    ((mm * dpi as f32) / 25.4).round() as i32
}

pub fn px_to_mm(px: i32, dpi: i32) -> f32 {
    (px as f32 * 25.4) / dpi.max(1) as f32
}

/// Converts millimeters to Win32 `DEVMODEW` units (tenths of a millimeter).
pub fn mm_to_tenths_mm(mm: f32) -> i16 {
    (mm.max(1.0) * 10.0)
        .round()
        .clamp(10.0, i16::MAX as f32) as i16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevNamesOffsets {
    pub w_driver_offset: u16,
    pub w_device_offset: u16,
    pub w_output_offset: u16,
    pub w_default: u16,
}

/// Builds the UTF-16 string payload and `u16` offsets for a Win32 `DEVNAMES` structure
/// (which starts with 4 `u16` fields = 8 bytes).
pub fn build_devnames_layout(driver: &str, device: &str, output: &str) -> (DevNamesOffsets, Vec<u16>) {
    let header_units: usize = 4; // size_of::<DEVNAMES>() / size_of::<u16>()
    let driver_u16: Vec<u16> = driver.encode_utf16().chain(std::iter::once(0)).collect();
    let device_u16: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
    let output_u16: Vec<u16> = output.encode_utf16().chain(std::iter::once(0)).collect();

    let w_driver_offset = header_units as u16;
    let w_device_offset = w_driver_offset + driver_u16.len() as u16;
    let w_output_offset = w_device_offset + device_u16.len() as u16;

    let mut payload = Vec::with_capacity(driver_u16.len() + device_u16.len() + output_u16.len());
    payload.extend_from_slice(&driver_u16);
    payload.extend_from_slice(&device_u16);
    payload.extend_from_slice(&output_u16);

    (
        DevNamesOffsets {
            w_driver_offset,
            w_device_offset,
            w_output_offset,
            w_default: 0,
        },
        payload,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevModePaperSpec {
    /// Short/feed tape width in tenths of mm (e.g. `180` = `18.0mm`).
    pub width_tenths_mm: i16,
    /// Feed cut length in tenths of mm (e.g. `350` = `35.0mm`).
    pub length_tenths_mm: i16,
    /// `true` = Landscape (content runs lengthwise on tape), `false` = Portrait (rotated 90°).
    pub landscape: bool,
}

pub fn compute_devmode_paper_spec(tab: LabelTab, jig: &JigLabelState) -> DevModePaperSpec {
    match tab {
        LabelTab::JigLabel | LabelTab::PositionLabel => DevModePaperSpec {
            width_tenths_mm: mm_to_tenths_mm(jig.clamped_tape_mm()),
            length_tenths_mm: mm_to_tenths_mm(jig.clamped_length_mm()),
            landscape: !jig.rotate_90,
        },
        LabelTab::ReturnLabel | LabelTab::TextOnly => DevModePaperSpec {
            width_tenths_mm: mm_to_tenths_mm(30.0),
            length_tenths_mm: mm_to_tenths_mm(80.0),
            landscape: true,
        },
    }
}

/// Computes the physical target rectangle for a `width_mm × height_mm` label on the selected printer page.
/// - Dedicated thermal/label printers sized near the target fill the page edge-to-edge (`left=0, top=0`).
/// - Larger sheets (A4 / Letter / Microsoft Print to PDF) place the label at exact physical dimensions
///   with a small top-left margin.
pub fn compute_target_label_rect_mm(
    page_w_px: i32,
    page_h_px: i32,
    dpi_x: i32,
    dpi_y: i32,
    width_mm: f32,
    height_mm: f32,
) -> LabelPrintRect {
    let target_w = mm_to_px(width_mm, dpi_x).max(1);
    let target_h = mm_to_px(height_mm, dpi_y).max(1);
    let is_label_stock = page_w_px <= (target_w as f32 * 1.25).round() as i32
        && page_h_px <= (target_h as f32 * 1.25).round() as i32;

    if is_label_stock {
        LabelPrintRect {
            left: 0,
            top: 0,
            width: page_w_px.max(1),
            height: page_h_px.max(1),
        }
    } else {
        let margin_x = mm_to_px(10.0, dpi_x).min((page_w_px - target_w).max(0) / 2);
        let margin_y = mm_to_px(10.0, dpi_y).min((page_h_px - target_h).max(0) / 2);
        LabelPrintRect {
            left: margin_x,
            top: margin_y,
            width: target_w.min(page_w_px).max(1),
            height: target_h.min(page_h_px).max(1),
        }
    }
}

/// Computes the physical target rectangle for an `80×30mm` label on the selected printer page.
#[cfg(test)]
pub fn compute_target_label_rect(
    page_w_px: i32,
    page_h_px: i32,
    dpi_x: i32,
    dpi_y: i32,
) -> LabelPrintRect {
    compute_target_label_rect_mm(page_w_px, page_h_px, dpi_x, dpi_y, 80.0, 30.0)
}

#[derive(Debug, Clone)]
pub struct JigLabelState {
    /// Jig / tool reference (also encoded directly into the QR code).
    pub code: String,
    /// Jig / tool name printed horizontally along the top row.
    pub name: String,
    /// P-Touch tape width / label height in mm (default: 18mm). Shared with Position Label.
    pub tape_height_mm: f32,
    /// P-Touch label cut length in mm (default: 35mm). Shared with Position Label.
    pub label_length_mm: f32,
    pub font_family: LabelFontFamily,
    pub weight: LabelFontWeight,
    pub size_scale: f32,
    /// Rotates printed output 90° clockwise for vertical P-Touch Cube tape feeding.
    /// UI preview and Print Preview always remain horizontal (`length × tape`).
    pub rotate_90: bool,
    pub show_qr: bool,
}

impl JigLabelState {
    pub fn clamped_tape_mm(&self) -> f32 {
        if self.tape_height_mm.is_finite() {
            self.tape_height_mm
                .clamp(MIN_PTOUCH_TAPE_MM, MAX_PTOUCH_TAPE_MM)
        } else {
            DEFAULT_PTOUCH_TAPE_MM
        }
    }

    pub fn clamped_length_mm(&self) -> f32 {
        if self.label_length_mm.is_finite() {
            self.label_length_mm
                .clamp(MIN_PTOUCH_LENGTH_MM, MAX_PTOUCH_LENGTH_MM)
        } else {
            DEFAULT_PTOUCH_LENGTH_MM
        }
    }

    /// Formats the configured P-Touch dimensions as `"<tape>×<length>mm"` (e.g. `"18×35mm"`).
    pub fn format_dims(&self) -> String {
        format!(
            "{}×{}mm",
            format_mm_value(self.clamped_tape_mm()),
            format_mm_value(self.clamped_length_mm())
        )
    }

    pub fn is_default_dims(&self) -> bool {
        (self.clamped_tape_mm() - DEFAULT_PTOUCH_TAPE_MM).abs() < 0.05
            && (self.clamped_length_mm() - DEFAULT_PTOUCH_LENGTH_MM).abs() < 0.05
    }

    pub fn reset_dimensions(&mut self) {
        self.tape_height_mm = DEFAULT_PTOUCH_TAPE_MM;
        self.label_length_mm = DEFAULT_PTOUCH_LENGTH_MM;
    }
}

impl Default for JigLabelState {
    fn default() -> Self {
        Self {
            code: "JC4081".to_string(),
            name: "Spirale / Coil Pipe".to_string(),
            tape_height_mm: DEFAULT_PTOUCH_TAPE_MM,
            label_length_mm: DEFAULT_PTOUCH_LENGTH_MM,
            font_family: LabelFontFamily::Arial,
            weight: LabelFontWeight::Bold,
            size_scale: 1.0,
            rotate_90: false,
            show_qr: true,
        }
    }
}

/// Lists installed Windows printer names for the Settings dropdown.
#[cfg(windows)]
pub fn list_installed_windows_printers() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-Printer | Sort-Object Name | Select-Object -ExpandProperty Name",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut printers: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();
    printers.dedup();
    printers
}

#[cfg(not(windows))]
pub fn list_installed_windows_printers() -> Vec<String> {
    Vec::new()
}

#[derive(Debug, Clone)]
pub struct ReturnLabelState {
    pub header: String,
    pub checks: [bool; 7],
    pub reason: String,
    pub date_str: String,
    pub technician: String,
}

impl Default for ReturnLabelState {
    fn default() -> Self {
        Self {
            header: "RETURN PART FROM WORKSHOP".to_string(),
            checks: [false; 7],
            reason: String::new(),
            date_str: today_label_date(),
            technician: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelFontFamily {
    Arial,
    ArialBlack,
    ArialNarrow,
    Tahoma,
    Verdana,
    SansSerif,
    Monospace,
}

impl LabelFontFamily {
    pub const ALL: &'static [LabelFontFamily] = &[
        LabelFontFamily::Arial,
        LabelFontFamily::ArialBlack,
        LabelFontFamily::ArialNarrow,
        LabelFontFamily::Tahoma,
        LabelFontFamily::Verdana,
        LabelFontFamily::SansSerif,
        LabelFontFamily::Monospace,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LabelFontFamily::Arial => "Arial (Thermal Default)",
            LabelFontFamily::ArialBlack => "Arial Black (Extra Thick)",
            LabelFontFamily::ArialNarrow => "Arial Narrow (Compact Bold)",
            LabelFontFamily::Tahoma => "Tahoma",
            LabelFontFamily::Verdana => "Verdana",
            LabelFontFamily::SansSerif => "Segoe UI",
            LabelFontFamily::Monospace => "Consolas (Monospace)",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LabelFontFamily::Arial => "arial",
            LabelFontFamily::ArialBlack => "arial_black",
            LabelFontFamily::ArialNarrow => "arial_narrow",
            LabelFontFamily::Tahoma => "tahoma",
            LabelFontFamily::Verdana => "verdana",
            LabelFontFamily::SansSerif => "segoe_ui",
            LabelFontFamily::Monospace => "consolas",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "arial_black" => LabelFontFamily::ArialBlack,
            "arial_narrow" => LabelFontFamily::ArialNarrow,
            "tahoma" => LabelFontFamily::Tahoma,
            "verdana" => LabelFontFamily::Verdana,
            "segoe_ui" => LabelFontFamily::SansSerif,
            "consolas" => LabelFontFamily::Monospace,
            _ => LabelFontFamily::Arial,
        }
    }

    #[cfg(windows)]
    pub fn win32_face_name(&self) -> &'static str {
        match self {
            LabelFontFamily::Arial => "Arial",
            LabelFontFamily::ArialBlack => "Arial Black",
            LabelFontFamily::ArialNarrow => "Arial Narrow",
            LabelFontFamily::Tahoma => "Tahoma",
            LabelFontFamily::Verdana => "Verdana",
            LabelFontFamily::SansSerif => "Segoe UI",
            LabelFontFamily::Monospace => "Consolas",
        }
    }

    #[cfg(test)]
    pub fn css_stack(&self) -> &'static str {
        match self {
            LabelFontFamily::Arial => "'Arial', Helvetica, sans-serif",
            LabelFontFamily::ArialBlack => "'Arial Black', Arial, sans-serif",
            LabelFontFamily::ArialNarrow => "'Arial Narrow', Arial, sans-serif",
            LabelFontFamily::Tahoma => "'Tahoma', Geneva, sans-serif",
            LabelFontFamily::Verdana => "'Verdana', Geneva, sans-serif",
            LabelFontFamily::SansSerif => "'Segoe UI', Arial, sans-serif",
            LabelFontFamily::Monospace => "'Consolas', 'Courier New', monospace",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelFontWeight {
    Normal,
    Bold,
    Heavy,
}

impl LabelFontWeight {
    pub const ALL: &'static [LabelFontWeight] = &[
        LabelFontWeight::Normal,
        LabelFontWeight::Bold,
        LabelFontWeight::Heavy,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LabelFontWeight::Normal => "Normal",
            LabelFontWeight::Bold => "Bold",
            LabelFontWeight::Heavy => "Heavy",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LabelFontWeight::Normal => "normal",
            LabelFontWeight::Bold => "bold",
            LabelFontWeight::Heavy => "heavy",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "normal" => LabelFontWeight::Normal,
            "bold" => LabelFontWeight::Bold,
            _ => LabelFontWeight::Heavy,
        }
    }

    pub fn win32_weight(&self) -> i32 {
        match self {
            LabelFontWeight::Normal => 400,
            LabelFontWeight::Bold => 700,
            LabelFontWeight::Heavy => 900,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelLineThickness {
    Thin,
    Medium,
    Thick,
}

impl LabelLineThickness {
    pub const ALL: &'static [LabelLineThickness] = &[
        LabelLineThickness::Thin,
        LabelLineThickness::Medium,
        LabelLineThickness::Thick,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LabelLineThickness::Thin => "Thin",
            LabelLineThickness::Medium => "Medium",
            LabelLineThickness::Thick => "Thick",
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LabelLineThickness::Thin => "thin",
            LabelLineThickness::Medium => "medium",
            LabelLineThickness::Thick => "thick",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "thin" => LabelLineThickness::Thin,
            "medium" => LabelLineThickness::Medium,
            _ => LabelLineThickness::Thick,
        }
    }

    pub fn divider_mm(&self) -> f32 {
        match self {
            LabelLineThickness::Thin => 0.30,
            LabelLineThickness::Medium => 0.45,
            LabelLineThickness::Thick => 0.60,
        }
    }

    pub fn checkbox_mm(&self) -> f32 {
        match self {
            LabelLineThickness::Thin => 0.32,
            LabelLineThickness::Medium => 0.46,
            LabelLineThickness::Thick => 0.58,
        }
    }

    pub fn checkmark_mm(&self) -> f32 {
        match self {
            LabelLineThickness::Thin => 0.52,
            LabelLineThickness::Medium => 0.68,
            LabelLineThickness::Thick => 0.85,
        }
    }

    pub fn preview_px(&self) -> f32 {
        match self {
            LabelLineThickness::Thin => 1.0_f32,
            LabelLineThickness::Medium => 1.6_f32,
            LabelLineThickness::Thick => 2.2_f32,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReturnLabelFontSettings {
    pub font_family: LabelFontFamily,
    pub weight: LabelFontWeight,
    pub size_scale: f32,
    pub line_thickness: LabelLineThickness,
    pub zebra_boost: bool,
}

impl Default for ReturnLabelFontSettings {
    fn default() -> Self {
        Self {
            font_family: LabelFontFamily::Arial,
            weight: LabelFontWeight::Heavy,
            size_scale: 1.05,
            line_thickness: LabelLineThickness::Thick,
            zebra_boost: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignH {
    Left,
    Center,
    Right,
}

impl TextAlignH {
    pub const ALL: &'static [TextAlignH] = &[TextAlignH::Left, TextAlignH::Center, TextAlignH::Right];

    pub fn label(&self) -> &'static str {
        match self {
            TextAlignH::Left => "Left",
            TextAlignH::Center => "Center",
            TextAlignH::Right => "Right",
        }
    }

    #[cfg(test)]
    pub fn css_value(&self) -> &'static str {
        match self {
            TextAlignH::Left => "left",
            TextAlignH::Center => "center",
            TextAlignH::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignV {
    Top,
    Middle,
    Bottom,
}

impl TextAlignV {
    pub const ALL: &'static [TextAlignV] = &[TextAlignV::Top, TextAlignV::Middle, TextAlignV::Bottom];

    pub fn label(&self) -> &'static str {
        match self {
            TextAlignV::Top => "Top",
            TextAlignV::Middle => "Middle",
            TextAlignV::Bottom => "Bottom",
        }
    }

    #[cfg(test)]
    pub fn css_justify(&self) -> &'static str {
        match self {
            TextAlignV::Top => "flex-start",
            TextAlignV::Middle => "center",
            TextAlignV::Bottom => "flex-end",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TextOnlyLabelState {
    pub text: String,
    pub font_family: LabelFontFamily,
    pub font_size_pt: f32,
    pub weight: LabelFontWeight,
    pub zebra_boost: bool,
    pub italic: bool,
    pub underline: bool,
    pub align_h: TextAlignH,
    pub align_v: TextAlignV,
}

impl Default for TextOnlyLabelState {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: LabelFontFamily::Arial,
            font_size_pt: 16.0,
            weight: LabelFontWeight::Bold,
            zebra_boost: true,
            italic: false,
            underline: false,
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Middle,
        }
    }
}

/// Opens the native Windows Print Dialog (`PrintDlgW`) directly inside the application
/// and renders the label (`80×30mm` Return/Text Only or configurable P-Touch Jig/Position label,
/// default `18×35mm`) using hardware-DPI Win32 GDI vector graphics and TrueType fonts.
/// Pre-selects `preferred_printer` if provided.
#[cfg(windows)]
pub fn print_label_native_dialog(
    tab: LabelTab,
    ret: &ReturnLabelState,
    ret_font: &ReturnLabelFontSettings,
    jig: &JigLabelState,
    pos_lbl: &PositionLabelState,
    txt: &TextOnlyLabelState,
    preferred_printer: Option<&str>,
) -> Result<PrintOutcome> {
    use anyhow::bail;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GlobalFree, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontIndirectW, CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW,
        FillRect, GetDeviceCaps, GetStockObject, LineTo, MoveToEx, Rectangle, ResetDCW,
        SelectObject, SetBkMode, SetGraphicsMode, SetTextColor, SetWorldTransform,
        CLEARTYPE_QUALITY, DEFAULT_CHARSET, DEVMODEW, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT,
        DMPAPER_USER, DM_IN_BUFFER, DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE,
        DM_PAPERWIDTH, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
        DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, GM_ADVANCED, GM_COMPATIBLE, HDC, HFONT,
        HOLLOW_BRUSH, HORZRES, LOGFONTW, LOGPIXELSX, LOGPIXELSY, NONANTIALIASED_QUALITY, PS_SOLID,
        TRANSPARENT, VERTRES, XFORM,
    };
    use windows_sys::Win32::Graphics::Printing::{
        ClosePrinter, DocumentPropertiesW, GetPrinterW, OpenPrinterW, PRINTER_HANDLE,
        PRINTER_INFO_2W,
    };
    use windows_sys::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, PrintDlgW, DEVNAMES, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC,
        PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    unsafe fn patch_devmode_paper(dm: &mut DEVMODEW, spec: DevModePaperSpec) {
        dm.Anonymous1.Anonymous1.dmOrientation = if spec.landscape {
            DMORIENT_LANDSCAPE as i16
        } else {
            DMORIENT_PORTRAIT as i16
        };
        dm.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_USER as i16;
        dm.Anonymous1.Anonymous1.dmPaperWidth = spec.width_tenths_mm;
        dm.Anonymous1.Anonymous1.dmPaperLength = spec.length_tenths_mm;
        dm.dmFields |= DM_ORIENTATION | DM_PAPERSIZE | DM_PAPERWIDTH | DM_PAPERLENGTH;
    }

    /// Allocates and validates a full `DEVMODEW` (preserving driver-private `dmDriverExtra`)
    /// with the requested paper width, cut length, and orientation for `printer_name`.
    unsafe fn build_devmode_for_printer(
        hwnd: windows_sys::Win32::Foundation::HWND,
        printer_name: &str,
        spec: DevModePaperSpec,
    ) -> *mut c_void {
        let trimmed = printer_name.trim();
        if trimmed.is_empty() {
            return std::ptr::null_mut();
        }
        let mut wide_name: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let mut h_printer = PRINTER_HANDLE {
            Value: std::ptr::null_mut(),
        };
        if OpenPrinterW(wide_name.as_mut_ptr(), &mut h_printer, std::ptr::null()) == 0
            || h_printer.Value.is_null()
        {
            return std::ptr::null_mut();
        }

        let needed = DocumentPropertiesW(
            hwnd,
            h_printer,
            wide_name.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null(),
            0,
        );
        if needed <= 0 || (needed as usize) < std::mem::size_of::<DEVMODEW>() {
            ClosePrinter(h_printer);
            return std::ptr::null_mut();
        }

        let hmem = GlobalAlloc(GHND, needed as usize);
        if hmem.is_null() {
            ClosePrinter(h_printer);
            return std::ptr::null_mut();
        }
        let dm_ptr = GlobalLock(hmem) as *mut DEVMODEW;
        if dm_ptr.is_null() {
            GlobalFree(hmem);
            ClosePrinter(h_printer);
            return std::ptr::null_mut();
        }

        let fetch_rc = DocumentPropertiesW(
            hwnd,
            h_printer,
            wide_name.as_mut_ptr(),
            dm_ptr,
            std::ptr::null(),
            DM_OUT_BUFFER,
        );
        if fetch_rc < 0 {
            GlobalUnlock(hmem);
            GlobalFree(hmem);
            ClosePrinter(h_printer);
            return std::ptr::null_mut();
        }

        patch_devmode_paper(&mut *dm_ptr, spec);

        // Let the driver validate and sync private dmDriverExtra fields (e.g. Brother P-Touch tape length)
        let _ = DocumentPropertiesW(
            hwnd,
            h_printer,
            wide_name.as_mut_ptr(),
            dm_ptr,
            dm_ptr,
            DM_IN_BUFFER | DM_OUT_BUFFER,
        );

        GlobalUnlock(hmem);
        ClosePrinter(h_printer);
        hmem
    }

    unsafe fn page_matches_expected_mm(
        page_w_px: i32,
        page_h_px: i32,
        dpi_x: i32,
        dpi_y: i32,
        expected_w_mm: f32,
        expected_h_mm: f32,
    ) -> bool {
        let actual_w_mm = px_to_mm(page_w_px, dpi_x);
        let actual_h_mm = px_to_mm(page_h_px, dpi_y);
        let w_ok = (actual_w_mm - expected_w_mm).abs() <= (expected_w_mm * 0.18).max(3.0);
        let h_ok = (actual_h_mm - expected_h_mm).abs() <= (expected_h_mm * 0.18).max(3.0);
        w_ok && h_ok
    }

    unsafe fn query_printer_port_name(
        h_printer: PRINTER_HANDLE,
    ) -> String {
        let mut needed: u32 = 0;
        let _ = GetPrinterW(h_printer, 2, std::ptr::null_mut(), 0, &mut needed);
        if needed == 0 || needed > 1024 * 1024 {
            return String::new();
        }
        let mut buf = vec![0u8; needed as usize];
        if GetPrinterW(h_printer, 2, buf.as_mut_ptr(), needed, &mut needed) == 0 {
            return String::new();
        }
        let info = &*(buf.as_ptr() as *const PRINTER_INFO_2W);
        if info.pPortName.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 256 && *info.pPortName.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(info.pPortName, len))
            .trim()
            .to_string()
    }

    unsafe fn build_devnames_for_printer(printer_name: &str) -> *mut c_void {
        let trimmed = printer_name.trim();
        if trimmed.is_empty() {
            return std::ptr::null_mut();
        }

        // Query the real spooler port name (e.g. "USB001", "WSD-...") via GetPrinterW level 2
        // so PrintDlgW reliably matches and pre-selects the requested printer instead of falling
        // back to the Windows default / first listed printer.
        let mut wide_name: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let mut port_name = String::new();
        let mut h_printer = PRINTER_HANDLE {
            Value: std::ptr::null_mut(),
        };
        if OpenPrinterW(wide_name.as_mut_ptr(), &mut h_printer, std::ptr::null()) != 0
            && !h_printer.Value.is_null()
        {
            port_name = query_printer_port_name(h_printer);
            ClosePrinter(h_printer);
        }

        let (dn, strings_utf16) = build_devnames_layout("winspool", trimmed, &port_name);
        let header_units = std::mem::size_of::<DEVNAMES>() / std::mem::size_of::<u16>();
        let total_units = header_units + strings_utf16.len();
        let total_bytes = total_units * std::mem::size_of::<u16>();

        let hmem = GlobalAlloc(GHND, total_bytes);
        if hmem.is_null() {
            return std::ptr::null_mut();
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(hmem);
            return std::ptr::null_mut();
        }
        std::ptr::write(
            ptr as *mut DEVNAMES,
            DEVNAMES {
                wDriverOffset: dn.w_driver_offset,
                wDeviceOffset: dn.w_device_offset,
                wOutputOffset: dn.w_output_offset,
                wDefault: dn.w_default,
            },
        );
        std::ptr::copy_nonoverlapping(
            strings_utf16.as_ptr(),
            ptr.add(header_units),
            strings_utf16.len(),
        );
        GlobalUnlock(hmem);
        hmem
    }

    unsafe fn read_devnames_device_name(hmem: *mut c_void) -> Option<String> {
        if hmem.is_null() {
            return None;
        }
        let ptr = GlobalLock(hmem) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let dn = std::ptr::read(ptr as *const DEVNAMES);
        let start = ptr.add(dn.wDeviceOffset as usize);
        let mut len = 0usize;
        while len < 512 && *start.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(start, len);
        let name = String::from_utf16_lossy(slice).trim().to_string();
        GlobalUnlock(hmem);
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    struct PrintDlgGuard {
        hdc: HDC,
        dev_mode: *mut c_void,
        dev_names: *mut c_void,
    }

    impl Drop for PrintDlgGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.hdc.is_null() {
                    DeleteDC(self.hdc);
                }
                if !self.dev_mode.is_null() {
                    GlobalFree(self.dev_mode);
                }
                if !self.dev_names.is_null() {
                    GlobalFree(self.dev_names);
                }
            }
        }
    }

    unsafe fn make_font(
        face: &str,
        pt: f32,
        dpi_y: i32,
        weight: i32,
        italic: bool,
        underline: bool,
        zebra_crisp: bool,
    ) -> HFONT {
        let mut lf = LOGFONTW::default();
        lf.lfHeight = -((pt * dpi_y as f32) / 72.0).round() as i32;
        lf.lfWeight = weight;
        lf.lfItalic = if italic { 1 } else { 0 };
        lf.lfUnderline = if underline { 1 } else { 0 };
        lf.lfCharSet = DEFAULT_CHARSET;
        lf.lfQuality = if zebra_crisp {
            NONANTIALIASED_QUALITY
        } else {
            CLEARTYPE_QUALITY
        };
        for (i, ch) in face.encode_utf16().take(31).enumerate() {
            lf.lfFaceName[i] = ch;
        }
        CreateFontIndirectW(&lf)
    }

    unsafe fn draw_hline(hdc: HDC, x1: i32, x2: i32, y: i32, pen_w: i32) {
        let pen = CreatePen(PS_SOLID, pen_w.max(1), 0x0000_0000);
        let old = SelectObject(hdc, pen);
        MoveToEx(hdc, x1, y, std::ptr::null_mut());
        LineTo(hdc, x2, y);
        SelectObject(hdc, old);
        DeleteObject(pen);
    }

    unsafe fn draw_text_in_rect(
        hdc: HDC,
        text: &str,
        rect: &mut RECT,
        flags: u32,
        zebra_boost: bool,
        dpi_x: i32,
    ) {
        if text.is_empty() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(hdc, wide.as_ptr(), wide.len() as i32, rect, flags);
        if zebra_boost {
            let dx = (dpi_x / 203).clamp(1, 3);
            let mut r2 = *rect;
            r2.left += dx;
            r2.right += dx;
            DrawTextW(hdc, wide.as_ptr(), wide.len() as i32, &mut r2, flags);
        }
    }

    unsafe fn measure_single_line_width(
        hdc: HDC,
        text: &str,
        zebra_boost: bool,
        dpi_x: i32,
    ) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        DrawTextW(
            hdc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut r,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let extra = if zebra_boost {
            (dpi_x / 203).clamp(1, 3) + 2
        } else {
            0
        };
        (r.right - r.left) + extra
    }

    unsafe fn render_return_label_gdi(
        hdc: HDC,
        target: LabelPrintRect,
        dpi_x: i32,
        dpi_y: i32,
        ret: &ReturnLabelState,
        ret_font: &ReturnLabelFontSettings,
    ) {
        let pad_x = mm_to_px(2.0, dpi_x);
        let pad_top = mm_to_px(1.2, dpi_y);
        let pad_bot = mm_to_px(1.5, dpi_y);

        let left = target.left + pad_x;
        let right = (target.left + target.width - pad_x).max(left + 20);
        let top = target.top + pad_top;
        let bottom = (target.top + target.height - pad_bot).max(top + 20);
        let inner_w = right - left;
        let inner_h = bottom - top;

        let y0 = top;
        let y1 = top + (inner_h * 23) / 100;
        let y2 = top + (inner_h * 49) / 100;
        let y3 = top + (inner_h * 76) / 100;
        let y4 = bottom;

        let div_pen_w = mm_to_px(ret_font.line_thickness.divider_mm(), dpi_y).max(1);
        let box_pen_w = mm_to_px(ret_font.line_thickness.checkbox_mm(), dpi_y).max(1);
        let chk_pen_w = mm_to_px(ret_font.line_thickness.checkmark_mm(), dpi_y).max(2);

        let face = ret_font.font_family.win32_face_name();
        let weight = ret_font.weight.win32_weight();
        let scale = ret_font.size_scale.clamp(0.80, 1.30);
        let boost = ret_font.zebra_boost;

        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, 0x0000_0000);

        // 1. Header Row (no outer frame)
        let hdr_pt = (9.5 * scale).clamp(7.0, 12.2);
        let f_header = make_font(face, hdr_pt, dpi_y, weight.max(700), false, false, boost);
        let old_font = SelectObject(hdc, f_header);
        let mut hdr_rect = RECT {
            left,
            top: y0,
            right,
            bottom: y1,
        };
        draw_text_in_rect(
            hdc,
            ret.header.trim(),
            &mut hdr_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, old_font);
        DeleteObject(f_header);
        draw_hline(hdc, left, right, y1, div_pen_w);

        // 2. Interactive Checkboxes Row
        let chk_pt = (8.0 * scale).clamp(6.4, 9.6);
        let f_chk = make_font(face, chk_pt, dpi_y, weight, false, false, boost);
        let old_font = SelectObject(hdc, f_chk);
        let box_sz = mm_to_px(3.0, dpi_y).max(8).min((y2 - y1 - 4).max(8));
        let mut lbl_gap = mm_to_px(0.8, dpi_x).max(2);
        let count = RETURN_CHECKBOX_LABELS.len();
        let mut label_widths = [0i32; 7];
        let mut item_widths = [0i32; 7];
        let mut total_items_w = 0i32;
        for (i, &lbl) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
            let lw = measure_single_line_width(hdc, lbl, boost, dpi_x);
            label_widths[i] = lw;
            item_widths[i] = lw + lbl_gap + box_sz;
            total_items_w += item_widths[i];
        }
        if total_items_w > inner_w - 6 {
            lbl_gap = 1;
            total_items_w = 0;
            for i in 0..count {
                item_widths[i] = label_widths[i] + lbl_gap + box_sz;
                total_items_w += item_widths[i];
            }
        }
        let gap_between = if count > 1 {
            ((inner_w - total_items_w) / (count as i32 - 1)).max(1)
        } else {
            0
        };
        let row_cy = (y1 + y2) / 2;
        let box_top = row_cy - box_sz / 2;
        let box_bot = box_top + box_sz;
        let hollow_brush = GetStockObject(HOLLOW_BRUSH);
        let old_brush = SelectObject(hdc, hollow_brush);

        let mut cursor_x = left;
        for (i, &lbl) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
            let lw = label_widths[i];
            let mut lbl_rect = RECT {
                left: cursor_x,
                top: y1,
                right: cursor_x + lw + 2,
                bottom: y2,
            };
            draw_text_in_rect(
                hdc,
                lbl,
                &mut lbl_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                boost,
                dpi_x,
            );

            let bx1 = cursor_x + lw + lbl_gap;
            let bx2 = bx1 + box_sz;
            let box_pen = CreatePen(PS_SOLID, box_pen_w, 0x0000_0000);
            let old_pen = SelectObject(hdc, box_pen);
            Rectangle(hdc, bx1, box_top, bx2, box_bot);
            SelectObject(hdc, old_pen);
            DeleteObject(box_pen);

            if ret.checks[i] {
                let chk_pen = CreatePen(PS_SOLID, chk_pen_w, 0x0000_0000);
                let old_pen = SelectObject(hdc, chk_pen);
                let p1x = bx1 + (box_sz * 22) / 100;
                let p1y = box_top + (box_sz * 54) / 100;
                let p2x = bx1 + (box_sz * 44) / 100;
                let p2y = box_top + (box_sz * 78) / 100;
                let p3x = bx1 + (box_sz * 82) / 100;
                let p3y = box_top + (box_sz * 24) / 100;
                MoveToEx(hdc, p1x, p1y, std::ptr::null_mut());
                LineTo(hdc, p2x, p2y);
                LineTo(hdc, p3x, p3y);
                SelectObject(hdc, old_pen);
                DeleteObject(chk_pen);
            }

            cursor_x += item_widths[i] + gap_between;
        }
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_font);
        DeleteObject(f_chk);
        draw_hline(hdc, left, right, y2, div_pen_w);

        // 3. Reason Row + Horizontal line below Reason (thick weight on BOTH label & value)
        let reason_pt = (8.6 * scale).clamp(6.8, 11.2);
        let f_reason_lbl = make_font(face, reason_pt, dpi_y, weight.max(700), false, false, boost);
        let f_reason_val = make_font(face, reason_pt, dpi_y, weight, false, false, boost);
        let old_font = SelectObject(hdc, f_reason_lbl);
        let reason_lbl = "Reason: ";
        let rlw = measure_single_line_width(hdc, reason_lbl, boost, dpi_x);
        let mut rl_rect = RECT {
            left,
            top: y2,
            right: (left + rlw + 4).min(right),
            bottom: y3,
        };
        draw_text_in_rect(
            hdc,
            reason_lbl,
            &mut rl_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, f_reason_val);
        let mut rv_rect = RECT {
            left: (left + rlw).min(right),
            top: y2,
            right,
            bottom: y3,
        };
        draw_text_in_rect(
            hdc,
            ret.reason.trim(),
            &mut rv_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, old_font);
        DeleteObject(f_reason_lbl);
        DeleteObject(f_reason_val);
        draw_hline(hdc, left, right, y3, div_pen_w);

        // 4. Footer Row (DATE + WORKSHOP TEC.) + Horizontal line below Date
        let foot_pt = (8.0 * scale).clamp(6.5, 10.2);
        let f_foot_lbl = make_font(face, foot_pt, dpi_y, weight.max(700), false, false, boost);
        let f_foot_val = make_font(face, foot_pt, dpi_y, weight, false, false, boost);
        let split_left_end = left + (inner_w * 45) / 100;
        let split_right_start = left + (inner_w * 47) / 100;

        // DATE
        let old_font = SelectObject(hdc, f_foot_lbl);
        let date_lbl = "DATE: ";
        let dlw = measure_single_line_width(hdc, date_lbl, boost, dpi_x);
        let mut dl_rect = RECT {
            left,
            top: y3,
            right: (left + dlw + 4).min(split_left_end),
            bottom: y4,
        };
        draw_text_in_rect(
            hdc,
            date_lbl,
            &mut dl_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, f_foot_val);
        let mut dv_rect = RECT {
            left: (left + dlw).min(split_left_end),
            top: y3,
            right: split_left_end,
            bottom: y4,
        };
        draw_text_in_rect(
            hdc,
            ret.date_str.trim(),
            &mut dv_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            boost,
            dpi_x,
        );

        // WORKSHOP TEC.
        SelectObject(hdc, f_foot_lbl);
        let tech_lbl = "WORKSHOP TEC.: ";
        let tlw = measure_single_line_width(hdc, tech_lbl, boost, dpi_x);
        let mut tl_rect = RECT {
            left: split_right_start,
            top: y3,
            right: (split_right_start + tlw + 4).min(right),
            bottom: y4,
        };
        draw_text_in_rect(
            hdc,
            tech_lbl,
            &mut tl_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, f_foot_val);
        let mut tv_rect = RECT {
            left: (split_right_start + tlw).min(right),
            top: y3,
            right,
            bottom: y4,
        };
        draw_text_in_rect(
            hdc,
            ret.technician.trim(),
            &mut tv_rect,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            boost,
            dpi_x,
        );
        SelectObject(hdc, old_font);
        DeleteObject(f_foot_lbl);
        DeleteObject(f_foot_val);
        draw_hline(hdc, left, right, y4, div_pen_w);
    }

    unsafe fn render_text_only_gdi(
        hdc: HDC,
        target: LabelPrintRect,
        dpi_x: i32,
        dpi_y: i32,
        txt: &TextOnlyLabelState,
    ) {
        let pad_x = mm_to_px(2.5, dpi_x);
        let pad_y = mm_to_px(1.8, dpi_y);
        let left = target.left + pad_x;
        let right = (target.left + target.width - pad_x).max(left + 20);
        let top = target.top + pad_y;
        let bottom = (target.top + target.height - pad_y).max(top + 20);

        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, 0x0000_0000);

        let font = make_font(
            txt.font_family.win32_face_name(),
            txt.font_size_pt.clamp(6.0, 72.0),
            dpi_y,
            txt.weight.win32_weight(),
            txt.italic,
            txt.underline,
            txt.zebra_boost,
        );
        let old_font = SelectObject(hdc, font);

        if !txt.text.is_empty() {
            let align_flag = match txt.align_h {
                TextAlignH::Left => DT_LEFT,
                TextAlignH::Center => DT_CENTER,
                TextAlignH::Right => DT_RIGHT,
            };
            let normalized = txt.text.replace("\r\n", "\n").replace('\n', "\r\n");
            let wide: Vec<u16> = normalized.encode_utf16().collect();
            let mut calc_rect = RECT {
                left,
                top,
                right,
                bottom,
            };
            DrawTextW(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut calc_rect,
                DT_WORDBREAK | DT_CALCRECT | align_flag | DT_NOPREFIX,
            );
            let measured_h = calc_rect.bottom - calc_rect.top;
            let box_h = bottom - top;
            let draw_top = match txt.align_v {
                TextAlignV::Top => top,
                TextAlignV::Middle => top + ((box_h - measured_h).max(0)) / 2,
                TextAlignV::Bottom => (bottom - measured_h).max(top),
            };
            let mut draw_rect = RECT {
                left,
                top: draw_top,
                right,
                bottom,
            };
            DrawTextW(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut draw_rect,
                DT_WORDBREAK | align_flag | DT_NOPREFIX,
            );
            if txt.zebra_boost {
                let dx = (dpi_x / 203).clamp(1, 3);
                let mut r2 = draw_rect;
                r2.left += dx;
                r2.right += dx;
                DrawTextW(
                    hdc,
                    wide.as_ptr(),
                    wide.len() as i32,
                    &mut r2,
                    DT_WORDBREAK | align_flag | DT_NOPREFIX,
                );
            }
        }

        SelectObject(hdc, old_font);
        DeleteObject(font);
    }

    unsafe fn render_jig_label_gdi(
        hdc: HDC,
        target: LabelPrintRect,
        dpi_x: i32,
        dpi_y: i32,
        jig: &JigLabelState,
    ) {
        let mut prev_mode = GM_COMPATIBLE;
        let mut identity = XFORM {
            eM11: 1.0,
            eM12: 0.0,
            eM21: 0.0,
            eM22: 1.0,
            eDx: 0.0,
            eDy: 0.0,
        };

        // When rotate_90 is enabled (for vertical P-Touch Cube tape), rotate coordinate space
        // 90° clockwise so the horizontal (length × tape) layout renders crisply lengthwise.
        let (logical_w, logical_h, eff_dpi_x, eff_dpi_y) = if jig.rotate_90 {
            prev_mode = SetGraphicsMode(hdc, GM_ADVANCED);
            let xform = XFORM {
                eM11: 0.0,
                eM12: 1.0,
                eM21: -1.0,
                eM22: 0.0,
                eDx: (target.left + target.width) as f32,
                eDy: target.top as f32,
            };
            SetWorldTransform(hdc, &xform);
            (target.height, target.width, dpi_y, dpi_x)
        } else {
            (target.width, target.height, dpi_x, dpi_y)
        };

        let origin_x = if jig.rotate_90 { 0 } else { target.left };
        let origin_y = if jig.rotate_90 { 0 } else { target.top };

        let pad_x = mm_to_px(1.6, eff_dpi_x).max(2);
        let pad_top = mm_to_px(1.0, eff_dpi_y).max(2);
        let pad_bot = mm_to_px(1.2, eff_dpi_y).max(2);

        let left = origin_x + pad_x;
        let right = (origin_x + logical_w - pad_x).max(left + 10);
        let top = origin_y + pad_top;
        let bottom = (origin_y + logical_h - pad_bot).max(top + 10);
        let inner_w = right - left;
        let inner_h = bottom - top;

        // Top row (32%): full-width Tool / Jig Name
        let name_h = (inner_h * 32) / 100;
        let name_bottom = top + name_h;
        let bottom_top = name_bottom + mm_to_px(0.6, eff_dpi_y).max(1);
        let bottom_h = (bottom - bottom_top).max(10);

        let face = jig.font_family.win32_face_name();
        let weight = jig.weight.win32_weight();
        let scale = jig.size_scale.clamp(0.80, 1.30);

        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, 0x0000_0000);

        // 1. Name (auto-shrink to fit width cleanly on one line)
        let name_text = jig.name.trim();
        if !name_text.is_empty() {
            let mut name_pt = (9.0 * scale).clamp(5.5, 13.0);
            let mut name_font = make_font(face, name_pt, eff_dpi_y, weight, false, false, true);
            let mut old = SelectObject(hdc, name_font);
            while name_pt > 5.0 {
                let w = measure_single_line_width(hdc, name_text, false, eff_dpi_x);
                if w <= inner_w {
                    break;
                }
                SelectObject(hdc, old);
                DeleteObject(name_font);
                name_pt -= 0.4;
                name_font = make_font(face, name_pt, eff_dpi_y, weight, false, false, true);
                old = SelectObject(hdc, name_font);
            }
            let mut nr = RECT {
                left,
                top,
                right,
                bottom: name_bottom,
            };
            draw_text_in_rect(
                hdc,
                name_text,
                &mut nr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                false,
                eff_dpi_x,
            );
            SelectObject(hdc, old);
            DeleteObject(name_font);
        }

        // 2. Bottom-left: crisp vector QR code encoding the tool reference
        let code_text = jig.code.trim();
        let mut code_left = left;
        if jig.show_qr && !code_text.is_empty() {
            if let Ok(qr) = crate::qr::encode_qr(code_text) {
                let qr_box = bottom_h.min((inner_w * 42) / 100).max(21);
                let module_px = (qr_box / qr.size as i32).max(1);
                let qr_draw_sz = module_px * qr.size as i32;
                let qr_x = left;
                let qr_y = bottom_top + ((bottom_h - qr_draw_sz).max(0)) / 2;

                let black_brush = CreateSolidBrush(0x0000_0000);
                for my in 0..qr.size {
                    for mx in 0..qr.size {
                        if qr.get(mx, my) {
                            let r = RECT {
                                left: qr_x + (mx as i32) * module_px,
                                top: qr_y + (my as i32) * module_px,
                                right: qr_x + ((mx + 1) as i32) * module_px,
                                bottom: qr_y + ((my + 1) as i32) * module_px,
                            };
                            FillRect(hdc, &r, black_brush);
                        }
                    }
                }
                DeleteObject(black_brush);
                code_left = qr_x + qr_draw_sz + mm_to_px(1.5, eff_dpi_x).max(3);
            }
        }

        // 3. Bottom-right: large bold Jig Code / Reference
        if !code_text.is_empty() {
            let avail_code_w = (right - code_left).max(10);
            let mut code_pt = (15.5 * scale).clamp(8.0, 24.0);
            let mut code_font =
                make_font(face, code_pt, eff_dpi_y, weight.max(700), false, false, true);
            let mut old = SelectObject(hdc, code_font);
            while code_pt > 6.5 {
                let w = measure_single_line_width(hdc, code_text, false, eff_dpi_x);
                if w <= avail_code_w {
                    break;
                }
                SelectObject(hdc, old);
                DeleteObject(code_font);
                code_pt -= 0.5;
                code_font =
                    make_font(face, code_pt, eff_dpi_y, weight.max(700), false, false, true);
                old = SelectObject(hdc, code_font);
            }
            let align = if jig.show_qr { DT_LEFT } else { DT_CENTER };
            let mut cr = RECT {
                left: code_left,
                top: bottom_top,
                right,
                bottom,
            };
            draw_text_in_rect(
                hdc,
                code_text,
                &mut cr,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                false,
                eff_dpi_x,
            );
            SelectObject(hdc, old);
            DeleteObject(code_font);
        }

        if jig.rotate_90 {
            identity.eM11 = 1.0;
            SetWorldTransform(hdc, &identity);
            SetGraphicsMode(hdc, prev_mode);
        }
    }

    unsafe fn render_position_label_gdi(
        hdc: HDC,
        target: LabelPrintRect,
        dpi_x: i32,
        dpi_y: i32,
        pos_lbl: &PositionLabelState,
        jig: &JigLabelState,
    ) {
        let mut prev_mode = GM_COMPATIBLE;
        let mut identity = XFORM {
            eM11: 1.0,
            eM12: 0.0,
            eM21: 0.0,
            eM22: 1.0,
            eDx: 0.0,
            eDy: 0.0,
        };

        let (logical_w, logical_h, eff_dpi_x, eff_dpi_y) = if jig.rotate_90 {
            prev_mode = SetGraphicsMode(hdc, GM_ADVANCED);
            let xform = XFORM {
                eM11: 0.0,
                eM12: 1.0,
                eM21: -1.0,
                eM22: 0.0,
                eDx: (target.left + target.width) as f32,
                eDy: target.top as f32,
            };
            SetWorldTransform(hdc, &xform);
            (target.height, target.width, dpi_y, dpi_x)
        } else {
            (target.width, target.height, dpi_x, dpi_y)
        };

        let origin_x = if jig.rotate_90 { 0 } else { target.left };
        let origin_y = if jig.rotate_90 { 0 } else { target.top };

        let pad_x = mm_to_px(1.4, eff_dpi_x).max(2);
        let pad_top = mm_to_px(0.9, eff_dpi_y).max(2);
        let pad_bot = mm_to_px(1.0, eff_dpi_y).max(2);

        let left = origin_x + pad_x;
        let right = (origin_x + logical_w - pad_x).max(left + 10);
        let top = origin_y + pad_top;
        let bottom = (origin_y + logical_h - pad_bot).max(top + 10);
        let inner_w = right - left;
        let inner_h = bottom - top;

        let name_h = (inner_h * 30) / 100;
        let name_bottom = top + name_h;
        let bottom_top = name_bottom + mm_to_px(0.5, eff_dpi_y).max(1);
        let bottom_h = (bottom - bottom_top).max(10);

        let face = jig.font_family.win32_face_name();
        let weight = jig.weight.win32_weight();
        let scale = jig.size_scale.clamp(0.80, 1.30);

        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, 0x0000_0000);

        // 1. Top row: Tool Name (or coordinate description if bin-only)
        let top_text = if !pos_lbl.name.trim().is_empty() {
            pos_lbl.name.trim().to_string()
        } else {
            pos_lbl.describe_position()
        };
        if !top_text.is_empty() {
            let mut name_pt = (8.5 * scale).clamp(5.0, 12.0);
            let mut name_font = make_font(face, name_pt, eff_dpi_y, weight, false, false, true);
            let mut old = SelectObject(hdc, name_font);
            while name_pt > 4.5 {
                let w = measure_single_line_width(hdc, &top_text, false, eff_dpi_x);
                if w <= inner_w {
                    break;
                }
                SelectObject(hdc, old);
                DeleteObject(name_font);
                name_pt -= 0.4;
                name_font = make_font(face, name_pt, eff_dpi_y, weight, false, false, true);
                old = SelectObject(hdc, name_font);
            }
            let mut nr = RECT {
                left,
                top,
                right,
                bottom: name_bottom,
            };
            draw_text_in_rect(
                hdc,
                &top_text,
                &mut nr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                false,
                eff_dpi_x,
            );
            SelectObject(hdc, old);
            DeleteObject(name_font);
        }

        // 2. Bottom-left: crisp vector QR code
        let qr_data = pos_lbl.qr_payload();
        let mut right_left = left;
        if jig.show_qr && !qr_data.is_empty() {
            if let Ok(qr) = crate::qr::encode_qr(&qr_data) {
                let qr_box = bottom_h.min((inner_w * 38) / 100).max(21);
                let module_px = (qr_box / qr.size as i32).max(1);
                let qr_draw_sz = module_px * qr.size as i32;
                let qr_x = left;
                let qr_y = bottom_top + ((bottom_h - qr_draw_sz).max(0)) / 2;

                let black_brush = CreateSolidBrush(0x0000_0000);
                for my in 0..qr.size {
                    for mx in 0..qr.size {
                        if qr.get(mx, my) {
                            let r = RECT {
                                left: qr_x + (mx as i32) * module_px,
                                top: qr_y + (my as i32) * module_px,
                                right: qr_x + ((mx + 1) as i32) * module_px,
                                bottom: qr_y + ((my + 1) as i32) * module_px,
                            };
                            FillRect(hdc, &r, black_brush);
                        }
                    }
                }
                DeleteObject(black_brush);
                right_left = qr_x + qr_draw_sz + mm_to_px(1.2, eff_dpi_x).max(3);
            }
        }

        // 3. Bottom-right: stacked bold Tool Reference + complete Position Coordinate
        let code_text = pos_lbl.code.trim();
        let pos_text = pos_lbl.formatted_position();
        let avail_w = (right - right_left).max(10);
        let align = if jig.show_qr { DT_LEFT } else { DT_CENTER };

        if !code_text.is_empty() {
            let mid_y = bottom_top + (bottom_h * 52) / 100;

            let mut code_pt = (11.5 * scale).clamp(6.0, 16.0);
            let mut code_font =
                make_font(face, code_pt, eff_dpi_y, weight.max(700), false, false, true);
            let mut old = SelectObject(hdc, code_font);
            while code_pt > 5.0 {
                if measure_single_line_width(hdc, code_text, false, eff_dpi_x) <= avail_w {
                    break;
                }
                SelectObject(hdc, old);
                DeleteObject(code_font);
                code_pt -= 0.4;
                code_font =
                    make_font(face, code_pt, eff_dpi_y, weight.max(700), false, false, true);
                old = SelectObject(hdc, code_font);
            }
            let mut cr = RECT {
                left: right_left,
                top: bottom_top,
                right,
                bottom: mid_y,
            };
            draw_text_in_rect(
                hdc,
                code_text,
                &mut cr,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                false,
                eff_dpi_x,
            );
            SelectObject(hdc, old);
            DeleteObject(code_font);

            if !pos_text.is_empty() {
                let mut pos_pt = (7.8 * scale).clamp(4.5, 11.5);
                let mut pos_font =
                    make_font(face, pos_pt, eff_dpi_y, weight.max(700), false, false, true);
                let mut old = SelectObject(hdc, pos_font);
                while pos_pt > 4.2 {
                    if measure_single_line_width(hdc, &pos_text, false, eff_dpi_x) <= avail_w {
                        break;
                    }
                    SelectObject(hdc, old);
                    DeleteObject(pos_font);
                    pos_pt -= 0.3;
                    pos_font =
                        make_font(face, pos_pt, eff_dpi_y, weight.max(700), false, false, true);
                    old = SelectObject(hdc, pos_font);
                }
                let mut pr = RECT {
                    left: right_left,
                    top: mid_y,
                    right,
                    bottom,
                };
                draw_text_in_rect(
                    hdc,
                    &pos_text,
                    &mut pr,
                    align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    false,
                    eff_dpi_x,
                );
                SelectObject(hdc, old);
                DeleteObject(pos_font);
            }
        } else if !pos_text.is_empty() {
            let mut pos_pt = (10.5 * scale).clamp(5.5, 15.0);
            let mut pos_font =
                make_font(face, pos_pt, eff_dpi_y, weight.max(700), false, false, true);
            let mut old = SelectObject(hdc, pos_font);
            while pos_pt > 4.5 {
                if measure_single_line_width(hdc, &pos_text, false, eff_dpi_x) <= avail_w {
                    break;
                }
                SelectObject(hdc, old);
                DeleteObject(pos_font);
                pos_pt -= 0.4;
                pos_font =
                    make_font(face, pos_pt, eff_dpi_y, weight.max(700), false, false, true);
                old = SelectObject(hdc, pos_font);
            }
            let mut pr = RECT {
                left: right_left,
                top: bottom_top,
                right,
                bottom,
            };
            draw_text_in_rect(
                hdc,
                &pos_text,
                &mut pr,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                false,
                eff_dpi_x,
            );
            SelectObject(hdc, old);
            DeleteObject(pos_font);
        }

        if jig.rotate_90 {
            identity.eM11 = 1.0;
            SetWorldTransform(hdc, &identity);
            SetGraphicsMode(hdc, prev_mode);
        }
    }

    unsafe {
        let owner_hwnd = GetForegroundWindow();
        let paper_spec = compute_devmode_paper_spec(tab, jig);
        let (target_w_mm, target_h_mm, doc_title_owned) = match tab {
            LabelTab::JigLabel | LabelTab::PositionLabel => {
                let tape_mm = jig.clamped_tape_mm();
                let len_mm = jig.clamped_length_mm();
                let dims = jig.format_dims();
                let name = if tab == LabelTab::PositionLabel {
                    format!("Position Label ({})\0", dims)
                } else {
                    format!("Jig Label ({})\0", dims)
                };
                if jig.rotate_90 {
                    (tape_mm, len_mm, name)
                } else {
                    (len_mm, tape_mm, name)
                }
            }
            _ => (80.0, 30.0, "Workshop Label (80x30mm)\0".to_string()),
        };

        let mut pd = PRINTDLGW::default();
        pd.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
        pd.hwndOwner = owner_hwnd;
        pd.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
        pd.nCopies = 1;
        pd.nMinPage = 1;
        pd.nMaxPage = 1;
        pd.nFromPage = 1;
        pd.nToPage = 1;
        if let Some(pref) = preferred_printer {
            pd.hDevNames = build_devnames_for_printer(pref);
            pd.hDevMode = build_devmode_for_printer(owner_hwnd, pref, paper_spec);
        }

        let ok = PrintDlgW(&mut pd);
        let guard = PrintDlgGuard {
            hdc: pd.hDC,
            dev_mode: pd.hDevMode,
            dev_names: pd.hDevNames,
        };

        if ok == 0 {
            let err = CommDlgExtendedError();
            if err == 0 {
                return Ok(PrintOutcome::Cancelled);
            }
            bail!("Windows Print Dialog error (code 0x{:X})", err);
        }

        if guard.hdc.is_null() {
            bail!("Selected printer did not provide a valid device context.");
        }

        let selected_printer = read_devnames_device_name(guard.dev_names);

        let hdc = guard.hdc;
        let mut dpi_x = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(72);
        let mut dpi_y = GetDeviceCaps(hdc, LOGPIXELSY as i32).max(72);
        let mut page_w = GetDeviceCaps(hdc, HORZRES as i32).max(1);
        let mut page_h = GetDeviceCaps(hdc, VERTRES as i32).max(1);

        // If the driver page still does not match our target label size (e.g. user changed
        // printers in the dialog or driver defaulted to 100mm), re-apply DEVMODEW + ResetDCW.
        if !page_matches_expected_mm(page_w, page_h, dpi_x, dpi_y, target_w_mm, target_h_mm) {
            if let Some(ref pname) = selected_printer {
                let updated_dm = build_devmode_for_printer(owner_hwnd, pname, paper_spec);
                if !updated_dm.is_null() {
                    let dm_ptr = GlobalLock(updated_dm) as *const DEVMODEW;
                    if !dm_ptr.is_null() {
                        let _ = ResetDCW(hdc, dm_ptr);
                        GlobalUnlock(updated_dm);
                        dpi_x = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(72);
                        dpi_y = GetDeviceCaps(hdc, LOGPIXELSY as i32).max(72);
                        page_w = GetDeviceCaps(hdc, HORZRES as i32).max(1);
                        page_h = GetDeviceCaps(hdc, VERTRES as i32).max(1);
                    }
                    GlobalFree(updated_dm);
                }
            }
        }

        // Report a helpful warning when a P-Touch / label job still receives an unexpected length
        // (e.g., driver locked to 100mm default). Skip warning on standard full sheets (A4/Letter/PDF).
        let driver_size_warning = if tab.is_ptouch()
            && !page_matches_expected_mm(page_w, page_h, dpi_x, dpi_y, target_w_mm, target_h_mm)
        {
            let actual_w = px_to_mm(page_w, dpi_x);
            let actual_h = px_to_mm(page_h, dpi_y);
            let is_large_sheet = actual_w >= 180.0 || actual_h >= 180.0;
            if is_large_sheet {
                None
            } else {
                Some(format!(
                    "Printer driver reported {}×{}mm instead of {} — check tape length in Printer Preferences.",
                    format_mm_value(actual_w),
                    format_mm_value(actual_h),
                    jig.format_dims()
                ))
            }
        } else {
            None
        };

        let target =
            compute_target_label_rect_mm(page_w, page_h, dpi_x, dpi_y, target_w_mm, target_h_mm);

        let doc_name: Vec<u16> = doc_title_owned.encode_utf16().collect();
        let di = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: doc_name.as_ptr(),
            lpszOutput: std::ptr::null(),
            lpszDatatype: std::ptr::null(),
            fwType: 0,
        };

        if StartDocW(hdc, &di) <= 0 {
            bail!("Failed to start Windows print job.");
        }

        let copies = pd.nCopies.max(1);
        for _ in 0..copies {
            if StartPage(hdc) <= 0 {
                EndDoc(hdc);
                bail!("Failed to start page in Windows print job.");
            }
            match tab {
                LabelTab::ReturnLabel => {
                    render_return_label_gdi(hdc, target, dpi_x, dpi_y, ret, ret_font)
                }
                LabelTab::JigLabel => render_jig_label_gdi(hdc, target, dpi_x, dpi_y, jig),
                LabelTab::PositionLabel => {
                    render_position_label_gdi(hdc, target, dpi_x, dpi_y, pos_lbl, jig)
                }
                LabelTab::TextOnly => render_text_only_gdi(hdc, target, dpi_x, dpi_y, txt),
            }
            if EndPage(hdc) <= 0 {
                EndDoc(hdc);
                bail!("Failed to finish page in Windows print job.");
            }
        }

        EndDoc(hdc);
        Ok(PrintOutcome::SentToPrinter {
            copies,
            printer_name: selected_printer,
            driver_size_warning,
        })
    }
}

#[cfg(not(windows))]
pub fn print_label_native_dialog(
    _tab: LabelTab,
    _ret: &ReturnLabelState,
    _ret_font: &ReturnLabelFontSettings,
    _jig: &JigLabelState,
    _pos_lbl: &PositionLabelState,
    _txt: &TextOnlyLabelState,
    _preferred_printer: Option<&str>,
) -> Result<PrintOutcome> {
    anyhow::bail!("Native Windows Print Dialog is only supported on Windows.")
}

#[cfg(test)]
fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
pub fn generate_print_html(
    tab: LabelTab,
    ret: &ReturnLabelState,
    txt: &TextOnlyLabelState,
) -> String {
    let body_markup = match tab {
        LabelTab::ReturnLabel => {
            let header = html_escape(ret.header.trim());
            let mut checks_html = String::new();
            for (idx, label) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
                let mark = if ret.checks[idx] { "&#10003;" } else { "" };
                checks_html.push_str(&format!(
                    r#"<span class="chk-item"><span class="chk-label">{label}</span><span class="chk-box">{mark}</span></span>"#,
                    label = html_escape(label),
                    mark = mark
                ));
            }
            let reason = html_escape(ret.reason.trim());
            let date_str = html_escape(ret.date_str.trim());
            let tech = html_escape(ret.technician.trim());

            format!(
                r#"<div class="label-sheet return-sheet">
  <div class="return-header">{header}</div>
  <div class="return-checks">{checks_html}</div>
  <div class="return-reason"><span class="field-lbl">Reason:</span> <span class="field-val">{reason}</span></div>
  <div class="return-footer">
    <span><span class="field-lbl">DATE:</span> {date_str}</span>
    <span><span class="field-lbl">WORKSHOP TEC.:</span> {tech}</span>
  </div>
</div>"#
            )
        }
        LabelTab::JigLabel | LabelTab::PositionLabel => {
            let code = html_escape(jig_code_placeholder());
            format!(r#"<div class="label-sheet jig-sheet">{}</div>"#, code)
        }
        LabelTab::TextOnly => {
            let escaped = html_escape(&txt.text);
            let font_stack = txt.font_family.css_stack();
            let size_pt = txt.font_size_pt.clamp(6.0, 72.0);
            let weight = txt.weight.win32_weight();
            let style = if txt.italic { "italic" } else { "normal" };
            let deco = if txt.underline { "underline" } else { "none" };
            let align_h = txt.align_h.css_value();
            let align_v = txt.align_v.css_justify();

            format!(
                r#"<div class="label-sheet text-sheet" style="justify-content: {align_v};">
  <div class="text-body" style="font-family: {font_stack}; font-size: {size_pt:.1}pt; font-weight: {weight}; font-style: {style}; text-decoration: {deco}; text-align: {align_h};">{escaped}</div>
</div>"#
            )
        }
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Workshop Label Print (80x30mm)</title>
<style>
  @page {{ size: 80mm 30mm; margin: 0; }}
  .return-header {{ border-bottom: 1px solid #000000; }}
  .return-checks {{ border-bottom: 1px solid #000000; }}
  .return-reason {{ border-bottom: 1px solid #000000; }}
  .return-footer {{ border-bottom: 1px solid #000000; }}
  @media print {{
    .label-sheet {{
      border: none !important;
      outline: none !important;
      box-shadow: none !important;
    }}
  }}
</style>
</head>
<body>
  {body_markup}
</body>
</html>
"#
    )
}

#[cfg(test)]
fn jig_code_placeholder() -> &'static str {
    "JC4081"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_target_label_rect_jig_35x18() {
        // 180 DPI Brother P-Touch Cube stocked with 35x18mm label (~248x128 px)
        let cube = compute_target_label_rect_mm(250, 130, 180, 180, 35.0, 18.0);
        assert_eq!(cube.left, 0);
        assert_eq!(cube.top, 0);
        assert_eq!(cube.width, 250);
        assert_eq!(cube.height, 130);

        // 600 DPI A4 sheet places jig label at exact 35x18mm with 10mm margin
        let a4 = compute_target_label_rect_mm(4960, 7015, 600, 600, 35.0, 18.0);
        assert_eq!(a4.left, mm_to_px(10.0, 600));
        assert_eq!(a4.top, mm_to_px(10.0, 600));
        assert_eq!(a4.width, mm_to_px(35.0, 600));
        assert_eq!(a4.height, mm_to_px(18.0, 600));
    }

    #[test]
    fn test_jig_label_settings_defaults() {
        let mut jig = JigLabelState::default();
        assert_eq!(jig.code, "JC4081");
        assert_eq!(jig.name, "Spirale / Coil Pipe");
        assert!((jig.tape_height_mm - 18.0).abs() < 0.001);
        assert!((jig.label_length_mm - 35.0).abs() < 0.001);
        assert_eq!(jig.format_dims(), "18×35mm");
        assert!(jig.is_default_dims());
        assert_eq!(jig.font_family, LabelFontFamily::Arial);
        assert_eq!(jig.weight, LabelFontWeight::Bold);
        assert!(!jig.rotate_90);
        assert!(jig.show_qr);

        jig.tape_height_mm = 12.0;
        jig.label_length_mm = 42.5;
        assert_eq!(jig.format_dims(), "12×42.5mm");
        assert!(!jig.is_default_dims());

        // Extreme values are clamped safely
        jig.tape_height_mm = 1.0;
        jig.label_length_mm = 500.0;
        assert!((jig.clamped_tape_mm() - MIN_PTOUCH_TAPE_MM).abs() < 0.001);
        assert!((jig.clamped_length_mm() - MAX_PTOUCH_LENGTH_MM).abs() < 0.001);

        jig.reset_dimensions();
        assert_eq!(jig.format_dims(), "18×35mm");
        assert!(jig.is_default_dims());
    }

    #[test]
    fn test_compute_target_label_rect_custom_ptouch_dims() {
        let a4 = compute_target_label_rect_mm(4960, 7015, 600, 600, 45.0, 24.0);
        assert_eq!(a4.width, mm_to_px(45.0, 600));
        assert_eq!(a4.height, mm_to_px(24.0, 600));
    }

    #[test]
    fn test_build_devnames_layout_offsets_and_strings() {
        let (offs, payload) = build_devnames_layout("winspool", "Brother PT-P710BT", "USB001");
        assert_eq!(offs.w_driver_offset, 4);
        assert_eq!(offs.w_default, 0);

        let read_cstr = |u16_offset: u16| -> String {
            let start = (u16_offset as usize) - 4;
            let end = payload[start..]
                .iter()
                .position(|&c| c == 0)
                .unwrap()
                + start;
            String::from_utf16_lossy(&payload[start..end])
        };
        assert_eq!(read_cstr(offs.w_driver_offset), "winspool");
        assert_eq!(read_cstr(offs.w_device_offset), "Brother PT-P710BT");
        assert_eq!(read_cstr(offs.w_output_offset), "USB001");
    }

    #[test]
    fn test_mm_to_tenths_mm_and_devmode_paper_spec() {
        assert_eq!(mm_to_tenths_mm(18.0), 180);
        assert_eq!(mm_to_tenths_mm(35.0), 350);
        assert_eq!(mm_to_tenths_mm(12.5), 125);
        assert_eq!(mm_to_tenths_mm(80.0), 800);
        assert_eq!(mm_to_tenths_mm(30.0), 300);
        assert_eq!(mm_to_tenths_mm(0.0), 10);

        let mut jig = JigLabelState::default();
        let spec_h = compute_devmode_paper_spec(LabelTab::JigLabel, &jig);
        assert_eq!(spec_h.width_tenths_mm, 180);
        assert_eq!(spec_h.length_tenths_mm, 350);
        assert!(spec_h.landscape);

        jig.rotate_90 = true;
        jig.tape_height_mm = 24.0;
        jig.label_length_mm = 50.0;
        let spec_v = compute_devmode_paper_spec(LabelTab::PositionLabel, &jig);
        assert_eq!(spec_v.width_tenths_mm, 240);
        assert_eq!(spec_v.length_tenths_mm, 500);
        assert!(!spec_v.landscape);

        let spec_ret = compute_devmode_paper_spec(LabelTab::ReturnLabel, &jig);
        assert_eq!(spec_ret.width_tenths_mm, 300);
        assert_eq!(spec_ret.length_tenths_mm, 800);
        assert!(spec_ret.landscape);
    }

    #[test]
    fn test_position_label_formatting_and_qr_payload() {
        let mut p = PositionLabelState::default();
        assert_eq!(p.formatted_position(), "SCA050-01-02-05");
        assert_eq!(p.qr_payload(), "JC4081");

        p.qr_mode = PositionQrMode::PositionCode;
        assert_eq!(p.qr_payload(), "SCA050-01-02-05");

        p.qr_mode = PositionQrMode::ReferenceAndPosition;
        assert_eq!(p.qr_payload(), "JC4081|SCA050-01-02-05");

        p.tier = PositionTier::Workbench;
        p.location = "WSB001".into();
        p.drawer = 2;
        assert_eq!(p.formatted_position(), "WSB001-02");
        assert_eq!(p.qr_payload(), "JC4081|WSB001-02");

        p.code.clear();
        p.qr_mode = PositionQrMode::ToolReference;
        assert_eq!(p.qr_payload(), "WSB001-02");
    }

    #[test]
    fn test_default_quick_reasons_count_and_order() {
        assert_eq!(DEFAULT_QUICK_REASONS.len(), 16);
        assert_eq!(DEFAULT_QUICK_REASONS[0], "Requotation");
        assert_eq!(DEFAULT_QUICK_REASONS[9], "Duplicate in picking");
        assert_eq!(DEFAULT_QUICK_REASONS[10], "NC");
        assert_eq!(DEFAULT_QUICK_REASONS[15], "CCD Refurbishment");
    }

    #[test]
    fn test_today_label_date_format() {
        let d = today_label_date();
        let parts: Vec<&str> = d.split('-').collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].len(), 4);
        assert_eq!(parts[1].len(), 3);
        assert_eq!(parts[2].len(), 2);
    }

    #[test]
    fn test_compute_target_label_rect_thermal_vs_a4() {
        // 203 DPI thermal printer stocked with 80x30mm label (~639x240 px)
        let thermal = compute_target_label_rect(640, 240, 203, 203);
        assert_eq!(thermal.left, 0);
        assert_eq!(thermal.top, 0);
        assert_eq!(thermal.width, 640);
        assert_eq!(thermal.height, 240);

        // 600 DPI A4 sheet (4960x7015 px) places label at exact 80x30mm with 10mm margin
        let a4 = compute_target_label_rect(4960, 7015, 600, 600);
        assert_eq!(a4.left, mm_to_px(10.0, 600));
        assert_eq!(a4.top, mm_to_px(10.0, 600));
        assert_eq!(a4.width, mm_to_px(80.0, 600));
        assert_eq!(a4.height, mm_to_px(30.0, 600));
    }

    #[test]
    fn test_return_label_font_settings_persistence_roundtrip() {
        let def = ReturnLabelFontSettings::default();
        assert_eq!(def.font_family, LabelFontFamily::Arial);
        assert_eq!(def.weight, LabelFontWeight::Heavy);
        assert_eq!(def.line_thickness, LabelLineThickness::Thick);
        assert!(def.zebra_boost);
        assert!((def.size_scale - 1.05).abs() < 0.001);

        for ff in LabelFontFamily::ALL {
            assert_eq!(LabelFontFamily::from_str(ff.as_str()), *ff);
        }
        for w in LabelFontWeight::ALL {
            assert_eq!(LabelFontWeight::from_str(w.as_str()), *w);
        }
        for lt in LabelLineThickness::ALL {
            assert_eq!(LabelLineThickness::from_str(lt.as_str()), *lt);
        }
        assert_eq!(LabelFontWeight::Heavy.win32_weight(), 900);
        assert!(LabelLineThickness::Thick.divider_mm() > LabelLineThickness::Thin.divider_mm());
    }

    #[test]
    fn test_generate_return_label_html_borderless_and_escaped() {
        let mut ret = ReturnLabelState::default();
        ret.checks[0] = true; // Sub
        ret.checks[4] = true; // Middle
        ret.reason = "Rework <Urgent> & Check".into();
        ret.technician = "Alex P.".into();

        let html = generate_print_html(LabelTab::ReturnLabel, &ret, &TextOnlyLabelState::default());
        assert!(html.contains("size: 80mm 30mm;"));
        assert!(html.contains(".return-reason { border-bottom: 1px solid #000000; }"));
        assert!(html.contains(".return-footer { border-bottom: 1px solid #000000; }"));
        assert!(html.contains("border: none !important;"));
        assert!(html.contains("outline: none !important;"));
        assert!(html.contains("Rework &lt;Urgent&gt; &amp; Check"));
        assert!(html.contains("Alex P."));
        assert!(html.contains("&#10003;"));
        assert!(!html.contains("...>"));
    }

    #[test]
    fn test_generate_return_label_html_empty_fields_no_ellipsis() {
        let ret = ReturnLabelState::default();
        let html = generate_print_html(LabelTab::ReturnLabel, &ret, &TextOnlyLabelState::default());
        assert!(!html.contains("..."));
    }

    #[test]
    fn test_generate_text_only_html_styles_and_borderless() {
        let txt = TextOnlyLabelState {
            text: "Line 1\nLine 2 & <More>".into(),
            font_family: LabelFontFamily::Verdana,
            font_size_pt: 22.0,
            weight: LabelFontWeight::Heavy,
            zebra_boost: true,
            italic: true,
            underline: true,
            align_h: TextAlignH::Right,
            align_v: TextAlignV::Bottom,
        };
        let html = generate_print_html(LabelTab::TextOnly, &ReturnLabelState::default(), &txt);
        assert!(html.contains("size: 80mm 30mm;"));
        assert!(html.contains("border: none !important;"));
        assert!(html.contains("font-size: 22.0pt;"));
        assert!(html.contains("font-weight: 900;"));
        assert!(html.contains("font-style: italic;"));
        assert!(html.contains("text-decoration: underline;"));
        assert!(html.contains("text-align: right;"));
        assert!(html.contains("justify-content: flex-end;"));
        assert!(html.contains("Line 1\nLine 2 &amp; &lt;More&gt;"));
    }
}
