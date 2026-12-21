use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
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
  @page {{
    size: 80mm 30mm;
    margin: 0;
  }}
  * {{
    box-sizing: border-box;
  }}
  html, body {{
    margin: 0;
    padding: 0;
    background: #f1f5f9;
    font-family: 'Segoe UI', Arial, sans-serif;
    color: #000000;
  }}
  .no-print {{
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 14px 20px;
    background: #ffffff;
    border-bottom: 1px solid #cbd5e1;
  }}
  .print-btn {{
    padding: 8px 18px;
    border: none;
    border-radius: 6px;
    background: #1d4ed8;
    color: #ffffff;
    font-size: 14px;
    font-weight: 700;
    cursor: pointer;
  }}
  .hint {{
    font-size: 13px;
    color: #475569;
  }}
  .stage {{
    display: flex;
    justify-content: center;
    padding: 28px 16px;
  }}
  .label-sheet {{
    width: 80mm;
    height: 30mm;
    background: #ffffff;
    color: #000000;
    outline: 1px dashed #94a3b8;
    overflow: hidden;
  }}
  .return-sheet {{
    padding: 1.8mm 2.5mm;
    font-family: 'Consolas', 'Courier New', monospace;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }}
  .return-header {{
    text-align: center;
    font-size: 9pt;
    font-weight: 700;
    letter-spacing: 0.3px;
    padding-bottom: 1mm;
  }}
  .return-checks {{
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 7.4pt;
    padding: 0.6mm 0;
  }}
  .chk-item {{
    display: inline-flex;
    align-items: center;
    gap: 0.9mm;
  }}
  .chk-label {{
    font-weight: 600;
  }}
  .chk-box {{
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 3.1mm;
    height: 3.1mm;
    border: 1px solid #000000;
    font-size: 7.5pt;
    font-weight: 700;
    line-height: 1;
  }}
  .return-reason {{
    flex: 1;
    display: flex;
    align-items: center;
    gap: 1.5mm;
    font-size: 8pt;
    padding: 0.6mm 0;
    overflow: hidden;
  }}
  .field-lbl {{
    font-weight: 700;
  }}
  .field-val {{
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }}
  .return-footer {{
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 7.5pt;
    padding-top: 0.6mm;
  }}
  .text-sheet {{
    padding: 2mm 3mm;
    display: flex;
    flex-direction: column;
  }}
  .text-body {{
    width: 100%;
    white-space: pre-wrap;
    word-break: break-word;
    line-height: 1.2;
    color: #000000;
  }}
  @media print {{
    .no-print {{
      display: none !important;
    }}
    html, body {{
      width: 80mm;
      height: 30mm;
      margin: 0 !important;
      padding: 0 !important;
      background: #ffffff !important;
      overflow: hidden;
    }}
    .stage {{
      display: block;
      padding: 0 !important;
      margin: 0 !important;
    }}
    .label-sheet,
    .return-header,
    .return-checks,
    .return-reason,
    .return-footer {{
      border: none !important;
      outline: none !important;
      box-shadow: none !important;
    }}
  }}
</style>
</head>
<body>
  <div class="no-print">
    <button class="print-btn" onclick="window.print()">Print Label (80x30mm)</button>
    <span class="hint">Set paper size to 80x30mm and margins to None. Outer borders are automatically removed when printing.</span>
  </div>
  <div class="stage">
    {body_markup}
  </div>
  <script>
    window.addEventListener('load', function() {{
      setTimeout(function() {{ window.print(); }}, 100);
    }});
  </script>
</body>
</html>
"#
    )
}

pub fn launch_local_print(
    app_data_dir: &Path,
    tab: LabelTab,
    ret: &ReturnLabelState,
    txt: &TextOnlyLabelState,
) -> Result<PathBuf> {
    std::fs::create_dir_all(app_data_dir)
        .with_context(|| format!("Failed to create app_data directory {:?}", app_data_dir))?;

    let raw_path = app_data_dir.join("label_print.html");
    let abs_path = if raw_path.is_absolute() {
        raw_path
    } else {
        std::env::current_dir()
            .context("Failed to resolve current directory")?
            .join(raw_path)
    };

    let html = generate_print_html(tab, ret, txt);
    std::fs::write(&abs_path, html)
        .with_context(|| format!("Failed to write print HTML to {:?}", abs_path))?;

    let file_url = url::Url::from_file_path(&abs_path)
        .map_err(|_| anyhow!("Cannot convert print path {:?} to file URL", abs_path))?;

    webbrowser::open(file_url.as_str())
        .with_context(|| format!("Failed to open browser print window for {}", file_url))?;

    Ok(abs_path)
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
    fn test_generate_return_label_html_borderless_and_escaped() {
        let mut ret = ReturnLabelState::default();
        ret.checks[0] = true; // Sub
        ret.checks[4] = true; // Middle
        ret.reason = "Rework <Urgent> & Check".into();
        ret.technician = "Alex P.".into();

        let html = generate_print_html(LabelTab::ReturnLabel, &ret, &TextOnlyLabelState::default());
        assert!(html.contains("size: 80mm 30mm;"));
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
