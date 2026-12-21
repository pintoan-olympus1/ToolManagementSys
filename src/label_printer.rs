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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTab {
    ReturnLabel,
    TextOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintOutcome {
    SentToPrinter { copies: u16 },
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

/// Computes the physical target rectangle for an `80×30mm` label on the selected printer page.
/// - Dedicated thermal/label printers sized near `80×30mm` fill the page edge-to-edge (`left=0, top=0`).
/// - Larger sheets (A4 / Letter / Microsoft Print to PDF) place the label at exact physical `80×30mm`
///   dimensions with a small top-left margin.
pub fn compute_target_label_rect(
    page_w_px: i32,
    page_h_px: i32,
    dpi_x: i32,
    dpi_y: i32,
) -> LabelPrintRect {
    let target_w = mm_to_px(80.0, dpi_x).max(1);
    let target_h = mm_to_px(30.0, dpi_y).max(1);
    let is_label_stock = page_w_px <= (target_w as f32 * 1.20).round() as i32
        && page_h_px <= (target_h as f32 * 1.20).round() as i32;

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
    SansSerif,
    Monospace,
    Verdana,
    Tahoma,
    Arial,
}

impl LabelFontFamily {
    pub const ALL: &'static [LabelFontFamily] = &[
        LabelFontFamily::SansSerif,
        LabelFontFamily::Monospace,
        LabelFontFamily::Verdana,
        LabelFontFamily::Tahoma,
        LabelFontFamily::Arial,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LabelFontFamily::SansSerif => "Segoe UI / Sans",
            LabelFontFamily::Monospace => "Monospace (Consolas)",
            LabelFontFamily::Verdana => "Verdana",
            LabelFontFamily::Tahoma => "Tahoma",
            LabelFontFamily::Arial => "Arial",
        }
    }

    #[cfg(windows)]
    pub fn win32_face_name(&self) -> &'static str {
        match self {
            LabelFontFamily::SansSerif => "Segoe UI",
            LabelFontFamily::Monospace => "Consolas",
            LabelFontFamily::Verdana => "Verdana",
            LabelFontFamily::Tahoma => "Tahoma",
            LabelFontFamily::Arial => "Arial",
        }
    }

    #[cfg(test)]
    pub fn css_stack(&self) -> &'static str {
        match self {
            LabelFontFamily::SansSerif => "'Segoe UI', Arial, sans-serif",
            LabelFontFamily::Monospace => "'Consolas', 'Courier New', monospace",
            LabelFontFamily::Verdana => "'Verdana', Geneva, sans-serif",
            LabelFontFamily::Tahoma => "'Tahoma', Geneva, sans-serif",
            LabelFontFamily::Arial => "'Arial', Helvetica, sans-serif",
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
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align_h: TextAlignH,
    pub align_v: TextAlignV,
}

impl Default for TextOnlyLabelState {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_family: LabelFontFamily::SansSerif,
            font_size_pt: 14.0,
            bold: false,
            italic: false,
            underline: false,
            align_h: TextAlignH::Center,
            align_v: TextAlignV::Middle,
        }
    }
}

/// Opens the native Windows Print Dialog (`PrintDlgW`) directly inside the application
/// and renders the `80×30mm` label using hardware-DPI Win32 GDI vector graphics and TrueType fonts.
/// No browser or third-party dialog is launched.
#[cfg(windows)]
pub fn print_label_native_dialog(
    tab: LabelTab,
    ret: &ReturnLabelState,
    txt: &TextOnlyLabelState,
) -> Result<PrintOutcome> {
    use anyhow::bail;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GlobalFree, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontIndirectW, CreatePen, DeleteDC, DeleteObject, DrawTextW, GetDeviceCaps,
        GetStockObject, LineTo, MoveToEx, Rectangle, SelectObject, SetBkMode, SetTextColor,
        CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
        DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, HDC, HFONT, HOLLOW_BRUSH,
        HORZRES, LOGFONTW, LOGPIXELSX, LOGPIXELSY, PS_SOLID, TRANSPARENT, VERTRES,
    };
    use windows_sys::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, PrintDlgW, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC,
        PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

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
        bold: bool,
        italic: bool,
        underline: bool,
    ) -> HFONT {
        let mut lf = LOGFONTW::default();
        lf.lfHeight = -((pt * dpi_y as f32) / 72.0).round() as i32;
        lf.lfWeight = if bold { 700 } else { 400 };
        lf.lfItalic = if italic { 1 } else { 0 };
        lf.lfUnderline = if underline { 1 } else { 0 };
        lf.lfCharSet = DEFAULT_CHARSET;
        lf.lfQuality = CLEARTYPE_QUALITY;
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

    unsafe fn draw_text_in_rect(hdc: HDC, text: &str, rect: &mut RECT, flags: u32) {
        if text.is_empty() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(hdc, wide.as_ptr(), wide.len() as i32, rect, flags);
    }

    unsafe fn measure_single_line_width(hdc: HDC, text: &str) -> i32 {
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
        r.right - r.left
    }

    unsafe fn render_return_label_gdi(
        hdc: HDC,
        target: LabelPrintRect,
        dpi_x: i32,
        dpi_y: i32,
        ret: &ReturnLabelState,
    ) {
        let pad_x = mm_to_px(2.2, dpi_x);
        let pad_top = mm_to_px(1.2, dpi_y);
        let pad_bot = mm_to_px(1.4, dpi_y);

        let left = target.left + pad_x;
        let right = (target.left + target.width - pad_x).max(left + 20);
        let top = target.top + pad_top;
        let bottom = (target.top + target.height - pad_bot).max(top + 20);
        let inner_w = right - left;
        let inner_h = bottom - top;

        let y0 = top;
        let y1 = top + (inner_h * 22) / 100;
        let y2 = top + (inner_h * 48) / 100;
        let y3 = top + (inner_h * 75) / 100;
        let y4 = bottom;

        let div_pen_w = mm_to_px(0.28, dpi_y).max(1);
        let box_pen_w = mm_to_px(0.30, dpi_y).max(1);
        let chk_pen_w = mm_to_px(0.50, dpi_y).max(2);

        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, 0x0000_0000);

        // 1. Header Row (no outer frame)
        let f_header = make_font("Consolas", 8.8, dpi_y, true, false, false);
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
        );
        SelectObject(hdc, old_font);
        DeleteObject(f_header);
        draw_hline(hdc, left, right, y1, div_pen_w);

        // 2. Interactive Checkboxes Row
        let f_chk = make_font("Consolas", 7.2, dpi_y, true, false, false);
        let old_font = SelectObject(hdc, f_chk);
        let box_sz = mm_to_px(3.0, dpi_y).max(8).min((y2 - y1 - 4).max(8));
        let lbl_gap = mm_to_px(0.8, dpi_x).max(2);
        let count = RETURN_CHECKBOX_LABELS.len();
        let mut item_widths = [0i32; 7];
        let mut total_items_w = 0i32;
        for (i, &lbl) in RETURN_CHECKBOX_LABELS.iter().enumerate() {
            let lw = measure_single_line_width(hdc, lbl);
            item_widths[i] = lw + lbl_gap + box_sz;
            total_items_w += item_widths[i];
        }
        let gap_between = if count > 1 {
            ((inner_w - total_items_w) / (count as i32 - 1)).max(mm_to_px(0.6, dpi_x))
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
            let lw = measure_single_line_width(hdc, lbl);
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

        // 3. Reason Row + Horizontal line below Reason
        let f_reason_lbl = make_font("Consolas", 7.8, dpi_y, true, false, false);
        let f_reason_val = make_font("Consolas", 7.8, dpi_y, false, false, false);
        let old_font = SelectObject(hdc, f_reason_lbl);
        let reason_lbl = "Reason: ";
        let rlw = measure_single_line_width(hdc, reason_lbl);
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
        );
        SelectObject(hdc, old_font);
        DeleteObject(f_reason_lbl);
        DeleteObject(f_reason_val);
        draw_hline(hdc, left, right, y3, div_pen_w);

        // 4. Footer Row (DATE + WORKSHOP TEC.) + Horizontal line below Date
        let f_foot_lbl = make_font("Consolas", 7.3, dpi_y, true, false, false);
        let f_foot_val = make_font("Consolas", 7.3, dpi_y, false, false, false);
        let split_left_end = left + (inner_w * 45) / 100;
        let split_right_start = left + (inner_w * 47) / 100;

        // DATE
        let old_font = SelectObject(hdc, f_foot_lbl);
        let date_lbl = "DATE: ";
        let dlw = measure_single_line_width(hdc, date_lbl);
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
        );

        // WORKSHOP TEC.
        SelectObject(hdc, f_foot_lbl);
        let tech_lbl = "WORKSHOP TEC.: ";
        let tlw = measure_single_line_width(hdc, tech_lbl);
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
            txt.bold,
            txt.italic,
            txt.underline,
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
        }

        SelectObject(hdc, old_font);
        DeleteObject(font);
    }

    unsafe {
        let mut pd = PRINTDLGW::default();
        pd.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
        pd.hwndOwner = GetForegroundWindow();
        pd.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
        pd.nCopies = 1;
        pd.nMinPage = 1;
        pd.nMaxPage = 1;
        pd.nFromPage = 1;
        pd.nToPage = 1;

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

        let hdc = guard.hdc;
        let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(72);
        let dpi_y = GetDeviceCaps(hdc, LOGPIXELSY as i32).max(72);
        let page_w = GetDeviceCaps(hdc, HORZRES as i32).max(1);
        let page_h = GetDeviceCaps(hdc, VERTRES as i32).max(1);
        let target = compute_target_label_rect(page_w, page_h, dpi_x, dpi_y);

        let doc_name: Vec<u16> = "Workshop Label (80x30mm)\0".encode_utf16().collect();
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
                LabelTab::ReturnLabel => render_return_label_gdi(hdc, target, dpi_x, dpi_y, ret),
                LabelTab::TextOnly => render_text_only_gdi(hdc, target, dpi_x, dpi_y, txt),
            }
            if EndPage(hdc) <= 0 {
                EndDoc(hdc);
                bail!("Failed to finish page in Windows print job.");
            }
        }

        EndDoc(hdc);
        Ok(PrintOutcome::SentToPrinter { copies })
    }
}

#[cfg(not(windows))]
pub fn print_label_native_dialog(
    _tab: LabelTab,
    _ret: &ReturnLabelState,
    _txt: &TextOnlyLabelState,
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
        LabelTab::TextOnly => {
            let escaped = html_escape(&txt.text);
            let font_stack = txt.font_family.css_stack();
            let size_pt = txt.font_size_pt.clamp(6.0, 72.0);
            let weight = if txt.bold { "700" } else { "400" };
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
mod tests {
    use super::*;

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
            bold: true,
            italic: true,
            underline: true,
            align_h: TextAlignH::Right,
            align_v: TextAlignV::Bottom,
        };
        let html = generate_print_html(LabelTab::TextOnly, &ReturnLabelState::default(), &txt);
        assert!(html.contains("size: 80mm 30mm;"));
        assert!(html.contains("border: none !important;"));
        assert!(html.contains("font-size: 22.0pt;"));
        assert!(html.contains("font-weight: 700;"));
        assert!(html.contains("font-style: italic;"));
        assert!(html.contains("text-decoration: underline;"));
        assert!(html.contains("text-align: right;"));
        assert!(html.contains("justify-content: flex-end;"));
        assert!(html.contains("Line 1\nLine 2 &amp; &lt;More&gt;"));
    }
}
