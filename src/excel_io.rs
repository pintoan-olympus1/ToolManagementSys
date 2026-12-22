use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use flate2::read::DeflateDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::models::{format_cents, parse_dollars_to_cents, AlertLevel, Tool, ToolCategory};

#[derive(Debug, Clone)]
pub struct ImportedToolRow {
    pub code: String,
    pub name: String,
    pub category: ToolCategory,
    pub work_standards: Vec<String>,
    pub models: Vec<String>,
    pub process: String,
    pub verification_status: String,
    pub evidence_source: String,
    pub description: String,
    pub central_qty: Option<i64>,
    pub central_location: Option<String>,
    pub min_central_qty: Option<i64>,
    pub unit_cost_cents: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct ParsedToolImport {
    pub sheet_name: String,
    pub rows: Vec<ImportedToolRow>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ImportSummary {
    pub tools_created: usize,
    pub tools_updated: usize,
    pub models_created: usize,
    pub work_standards_created: usize,
    pub links_added: usize,
}

/// Parses either an Excel `.xlsx` workbook or a `.csv` file into normalized `ImportedToolRow` entries.
pub fn parse_tool_table_file(path: &Path) -> Result<ParsedToolImport> {
    let is_csv = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("csv"))
        .unwrap_or(false);
    if is_csv {
        parse_tool_table_csv(path)
    } else {
        parse_tool_table_xlsx(path)
    }
}

/// Parses a UTF-8 (with optional BOM) RFC 4180 `.csv` file into normalized `ImportedToolRow` entries.
pub fn parse_tool_table_csv(path: &Path) -> Result<ParsedToolImport> {
    let raw = fs::read_to_string(path)
        .with_context(|| format!("Failed to read CSV file '{}'", path.display()))?;
    let content = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    let grid = parse_csv_grid(content);
    let label = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("CSV")
        .to_string();
    parse_grid_into_import(label, &grid)
}

/// Parses an Excel `.xlsx` file (such as `tooltable.xlsx`) into normalized `ImportedToolRow` entries.
pub fn parse_tool_table_xlsx(path: &Path) -> Result<ParsedToolImport> {
    let bytes = fs::read(path)
        .with_context(|| format!("Failed to read Excel file '{}'", path.display()))?;
    let entries = read_zip_entries(&bytes)
        .with_context(|| format!("'{}' is not a valid .xlsx archive", path.display()))?;

    let (sheet_name, sheet_path) = resolve_first_worksheet(&entries)?;
    let shared_strings = match entries.get("xl/sharedStrings.xml") {
        Some(raw) => parse_shared_strings(&String::from_utf8_lossy(raw))?,
        None => Vec::new(),
    };

    let sheet_xml_bytes = entries
        .get(&sheet_path)
        .or_else(|| entries.get("xl/worksheets/sheet1.xml"))
        .ok_or_else(|| anyhow!("Worksheet '{}' not found inside .xlsx archive", sheet_path))?;

    let grid = parse_worksheet_rows(&String::from_utf8_lossy(sheet_xml_bytes), &shared_strings)?;
    parse_grid_into_import(sheet_name, &grid)
}

fn parse_grid_into_import(sheet_name: String, grid: &[Vec<String>]) -> Result<ParsedToolImport> {
    if grid.is_empty() {
        bail!("Worksheet '{}' is empty.", sheet_name);
    }

    // Locate the header row (first non-empty row containing a recognized Reference/Code column)
    let mut header_idx = None;
    let mut cols = ColumnMap::default();
    for (idx, row) in grid.iter().enumerate().take(10) {
        let candidate = map_header_columns(row);
        if candidate.reference.is_some() {
            header_idx = Some(idx);
            cols = candidate;
            break;
        }
    }

    let Some(header_row_idx) = header_idx else {
        bail!(
            "Could not find a 'Reference' (or 'Code' / 'Tool Code') header column in sheet '{}'.",
            sheet_name
        );
    };

    let mut warnings = Vec::new();
    let mut merged_rows: Vec<ImportedToolRow> = Vec::new();
    let mut code_to_idx: HashMap<String, usize> = HashMap::new();

    for (offset, row) in grid.iter().skip(header_row_idx + 1).enumerate() {
        let excel_row_num = header_row_idx + offset + 2;
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }

        let code = cell_str(row, cols.reference).trim().to_string();
        if code.is_empty() {
            warnings.push(format!("Row {}: skipped (empty Reference).", excel_row_num));
            continue;
        }

        let raw_name = cell_str(row, cols.name).trim().to_string();
        let name = if raw_name.is_empty() {
            code.clone()
        } else {
            raw_name
        };

        let raw_ws = cell_str(row, cols.work_standard);
        let work_standards = parse_work_standard_list(raw_ws);
        let models = parse_model_list(cell_str(row, cols.models));

        let process = cell_str(row, cols.process).trim().to_string();
        let verification_status = cell_str(row, cols.verification_status).trim().to_string();
        let evidence_source = cell_str(row, cols.evidence_source).trim().to_string();
        let description = cell_str(row, cols.description).trim().to_string();

        let category = cols
            .category
            .map(|c| cell_str(row, Some(c)).trim())
            .filter(|s| !s.is_empty())
            .map(ToolCategory::from_str)
            .unwrap_or_else(|| infer_category_from_name(&name));

        let central_qty = parse_optional_i64(cell_str(row, cols.central_qty));
        let min_central_qty = parse_optional_i64(cell_str(row, cols.min_central_qty));
        let central_location = cols
            .central_location
            .map(|c| cell_str(row, Some(c)).trim().to_string())
            .filter(|s| !s.is_empty());
        let unit_cost_cents = {
            let raw = cell_str(row, cols.unit_cost).trim();
            if raw.is_empty() {
                None
            } else {
                parse_dollars_to_cents(raw).ok()
            }
        };

        let key = code.to_ascii_uppercase();
        if let Some(&existing_idx) = code_to_idx.get(&key) {
            let existing = &mut merged_rows[existing_idx];
            if existing.name == existing.code && name != code {
                existing.name = name;
            }
            for ws in work_standards {
                if !existing
                    .work_standards
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&ws))
                {
                    existing.work_standards.push(ws);
                }
            }
            for m in models {
                if !existing.models.iter().any(|x| x.eq_ignore_ascii_case(&m)) {
                    existing.models.push(m);
                }
            }
            if existing.process.is_empty() && !process.is_empty() {
                existing.process = process;
            }
            if existing.verification_status.is_empty() && !verification_status.is_empty() {
                existing.verification_status = verification_status;
            }
            if existing.evidence_source.is_empty() && !evidence_source.is_empty() {
                existing.evidence_source = evidence_source;
            }
            if existing.description.is_empty() && !description.is_empty() {
                existing.description = description;
            }
        } else {
            code_to_idx.insert(key, merged_rows.len());
            merged_rows.push(ImportedToolRow {
                code,
                name,
                category,
                work_standards,
                models,
                process,
                verification_status,
                evidence_source,
                description,
                central_qty,
                central_location,
                min_central_qty,
                unit_cost_cents,
            });
        }
    }

    Ok(ParsedToolImport {
        sheet_name,
        rows: merged_rows,
        warnings,
    })
}

/// Exports the given filtered tool list to a UTF-8 (with BOM) RFC 4180 CSV file.
pub fn export_filtered_tools_csv(path: &Path, tools: &[Tool]) -> Result<()> {
    let file = File::create(path)
        .with_context(|| format!("Failed to create CSV file '{}'", path.display()))?;
    let mut writer = BufWriter::new(file);

    // UTF-8 BOM so Microsoft Excel detects UTF-8 encoding automatically
    writer.write_all(&[0xEF, 0xBB, 0xBF])?;

    let headers = [
        "Reference",
        "Work Standard",
        "Models",
        "Tool Name / Description",
        "Category",
        "Process",
        "Verification Status",
        "Evidence Source",
        "Central Qty",
        "Central Bin",
        "Workbench Qty",
        "Total Qty",
        "Unit Cost",
        "Total Value",
        "Stock Status",
    ];
    write_csv_row(&mut writer, &headers)?;

    for tool in tools {
        let ws_str = if tool.work_standards.is_empty() {
            "Unassigned".to_string()
        } else {
            tool.work_standards
                .iter()
                .map(|w| w.work_standard_code.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };

        let models_str = tool
            .models
            .iter()
            .map(|m| m.model_code.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        let status_str = match tool.alert_level() {
            Some(AlertLevel::OutOfStock) => "Out of Stock",
            Some(AlertLevel::LowStock) => "Low Stock",
            None => "OK",
        };

        let central_qty = tool.central_qty.to_string();
        let wb_qty = tool.workbench_qty.to_string();
        let total_qty = tool.total_qty().to_string();
        let unit_cost = format_cents(tool.unit_cost_cents);
        let total_val = format_cents(tool.total_value_cents());

        let fields = [
            tool.code.as_str(),
            ws_str.as_str(),
            models_str.as_str(),
            tool.name.as_str(),
            tool.category.as_str(),
            tool.process.as_str(),
            tool.verification_status.as_str(),
            tool.evidence_source.as_str(),
            central_qty.as_str(),
            tool.central_location.as_str(),
            wb_qty.as_str(),
            total_qty.as_str(),
            unit_cost.as_str(),
            total_val.as_str(),
            status_str,
        ];
        write_csv_row(&mut writer, &fields)?;
    }

    writer.flush()?;
    Ok(())
}

fn parse_csv_grid(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                other => field.push(other),
            }
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn write_csv_row<W: Write>(writer: &mut W, fields: &[&str]) -> Result<()> {
    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            writer.write_all(b",")?;
        }
        let needs_quotes = field.contains(',')
            || field.contains('"')
            || field.contains('\n')
            || field.contains('\r');
        if needs_quotes {
            writer.write_all(b"\"")?;
            for ch in field.chars() {
                if ch == '"' {
                    writer.write_all(b"\"\"")?;
                } else {
                    let mut buf = [0u8; 4];
                    writer.write_all(ch.encode_utf8(&mut buf).as_bytes())?;
                }
            }
            writer.write_all(b"\"")?;
        } else {
            writer.write_all(field.as_bytes())?;
        }
    }
    writer.write_all(b"\r\n")?;
    Ok(())
}

#[derive(Default)]
struct ColumnMap {
    reference: Option<usize>,
    work_standard: Option<usize>,
    models: Option<usize>,
    name: Option<usize>,
    process: Option<usize>,
    verification_status: Option<usize>,
    evidence_source: Option<usize>,
    description: Option<usize>,
    category: Option<usize>,
    central_qty: Option<usize>,
    central_location: Option<usize>,
    min_central_qty: Option<usize>,
    unit_cost: Option<usize>,
}

fn normalize_header(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .replace(['_', '-', '/'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn map_header_columns(header_row: &[String]) -> ColumnMap {
    let mut map = ColumnMap::default();
    for (idx, raw) in header_row.iter().enumerate() {
        let norm = normalize_header(raw);
        if norm.is_empty() {
            continue;
        }
        match norm.as_str() {
            "reference" | "ref" | "code" | "tool code" | "jig" | "jig code" | "tool ref" => {
                map.reference.get_or_insert(idx);
            }
            "work standard" | "work standards" | "ws" | "workstandard" => {
                map.work_standard.get_or_insert(idx);
            }
            "models" | "model" | "product models" | "applicable models" => {
                map.models.get_or_insert(idx);
            }
            "tool name description" | "tool name" | "name" | "jig name" => {
                map.name.get_or_insert(idx);
            }
            "description" | "notes" => {
                if map.name.is_none() {
                    map.name = Some(idx);
                } else {
                    map.description.get_or_insert(idx);
                }
            }
            "process" => {
                map.process.get_or_insert(idx);
            }
            "verification status" | "status" => {
                map.verification_status.get_or_insert(idx);
            }
            "evidence source" | "source" | "manual" | "reference doc" => {
                map.evidence_source.get_or_insert(idx);
            }
            "category" | "type" => {
                map.category.get_or_insert(idx);
            }
            "central qty" | "qty" | "quantity" => {
                map.central_qty.get_or_insert(idx);
            }
            "central bin" | "central location" | "bin" | "location" => {
                map.central_location.get_or_insert(idx);
            }
            "min qty" | "min central qty" | "min stock" => {
                map.min_central_qty.get_or_insert(idx);
            }
            "unit cost" | "cost" => {
                map.unit_cost.get_or_insert(idx);
            }
            _ => {}
        }
    }
    map
}

fn cell_str(row: &[String], col: Option<usize>) -> &str {
    col.and_then(|i| row.get(i))
        .map(String::as_str)
        .unwrap_or("")
}

fn parse_optional_i64(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(v) = trimmed.parse::<i64>() {
        return Some(v.max(0));
    }
    trimmed.parse::<f64>().ok().map(|f| (f.round() as i64).max(0))
}

fn parse_work_standard_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for token in raw.split([',', ';', '\n', '\r']) {
        let t = token.trim();
        if t.is_empty()
            || t.eq_ignore_ascii_case("unassigned")
            || t.eq_ignore_ascii_case("none")
            || t.eq_ignore_ascii_case("n/a")
            || t == "-"
        {
            continue;
        }
        let upper = t.to_ascii_uppercase();
        if seen.insert(upper) {
            out.push(t.to_string());
        }
    }
    out
}

fn parse_model_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for token in raw.split([',', ';', '\n', '\r']) {
        let t = token.trim();
        if t.is_empty()
            || t.eq_ignore_ascii_case("unassigned")
            || t.eq_ignore_ascii_case("none")
            || t.eq_ignore_ascii_case("n/a")
            || t == "-"
        {
            continue;
        }
        let upper = t.to_ascii_uppercase();
        if seen.insert(upper) {
            out.push(t.to_string());
        }
    }
    out
}

fn infer_category_from_name(name: &str) -> ToolCategory {
    let lower = name.to_ascii_lowercase();
    if lower.contains("jig") {
        ToolCategory::Jig
    } else if lower.contains("torque") {
        ToolCategory::TorqueTool
    } else if lower.contains("gauge") || lower.contains("gage") || lower.contains("checker") {
        ToolCategory::Gauge
    } else if lower.contains("fixture") || lower.contains("holder") || lower.contains("clamp") {
        ToolCategory::Fixture
    } else if lower.contains("driver")
        || lower.contains("wrench")
        || lower.contains("plier")
        || lower.contains("chuck")
    {
        ToolCategory::HandTool
    } else {
        ToolCategory::Jig
    }
}

// -----------------------------------------------------------------------------
// Minimal Pure-Rust PKZIP Central Directory Reader
// -----------------------------------------------------------------------------

fn read_u16_le(data: &[u8], off: usize) -> Result<u16> {
    let slice = data
        .get(off..off + 2)
        .ok_or_else(|| anyhow!("Unexpected EOF reading ZIP u16"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Result<u32> {
    let slice = data
        .get(off..off + 4)
        .ok_or_else(|| anyhow!("Unexpected EOF reading ZIP u32"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_zip_entries(data: &[u8]) -> Result<HashMap<String, Vec<u8>>> {
    if data.len() < 22 {
        bail!("File is too small to be a ZIP/.xlsx archive");
    }

    // Locate End of Central Directory (EOCD) signature 0x06054b50 from the end
    let min_eocd = data.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for pos in (min_eocd..=data.len() - 22).rev() {
        if read_u32_le(data, pos)? == 0x0605_4b50 {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd_pos = eocd_pos.ok_or_else(|| anyhow!("ZIP End of Central Directory not found"))?;

    let entry_count = read_u16_le(data, eocd_pos + 10)? as usize;
    let cd_offset = read_u32_le(data, eocd_pos + 16)? as usize;

    let mut entries = HashMap::with_capacity(entry_count);
    let mut pos = cd_offset;

    for _ in 0..entry_count {
        if pos + 46 > data.len() || read_u32_le(data, pos)? != 0x0201_4b50 {
            bail!("Invalid ZIP Central Directory header");
        }
        let method = read_u16_le(data, pos + 10)?;
        let comp_size = read_u32_le(data, pos + 20)? as usize;
        let name_len = read_u16_le(data, pos + 28)? as usize;
        let extra_len = read_u16_le(data, pos + 30)? as usize;
        let comment_len = read_u16_le(data, pos + 32)? as usize;
        let local_header_offset = read_u32_le(data, pos + 42)? as usize;

        let name_bytes = data
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| anyhow!("Truncated ZIP filename"))?;
        let name = String::from_utf8_lossy(name_bytes).replace('\\', "/");

        pos += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }

        if local_header_offset + 30 > data.len()
            || read_u32_le(data, local_header_offset)? != 0x0403_4b50
        {
            bail!("Invalid ZIP Local File Header for '{}'", name);
        }
        let lfh_name_len = read_u16_le(data, local_header_offset + 26)? as usize;
        let lfh_extra_len = read_u16_le(data, local_header_offset + 28)? as usize;
        let data_start = local_header_offset + 30 + lfh_name_len + lfh_extra_len;
        let comp_slice = data
            .get(data_start..data_start + comp_size)
            .ok_or_else(|| anyhow!("Truncated ZIP entry data for '{}'", name))?;

        let content = match method {
            0 => comp_slice.to_vec(),
            8 => {
                let mut decoder = DeflateDecoder::new(comp_slice);
                let mut out = Vec::new();
                decoder
                    .read_to_end(&mut out)
                    .with_context(|| format!("Failed to inflate ZIP entry '{}'", name))?;
                out
            }
            other => bail!("Unsupported ZIP compression method {} for '{}'", other, name),
        };

        entries.insert(name, content);
    }

    Ok(entries)
}

// -----------------------------------------------------------------------------
// OOXML Workbook / SharedStrings / Worksheet XML Parsers
// -----------------------------------------------------------------------------

fn resolve_first_worksheet(entries: &HashMap<String, Vec<u8>>) -> Result<(String, String)> {
    let mut sheet_name = "Sheet1".to_string();
    let mut rel_id: Option<String> = None;

    if let Some(wb_bytes) = entries.get("xl/workbook.xml") {
        let xml = String::from_utf8_lossy(wb_bytes);
        let mut reader = Reader::from_str(&xml);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                    if e.local_name().as_ref() == b"sheet" =>
                {
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.unescape_value().unwrap_or_default().into_owned();
                        if key == b"name" {
                            sheet_name = val;
                        } else if key.ends_with(b":id") || key == b"r:id" {
                            rel_id = Some(val);
                        }
                    }
                    break;
                }
                Ok(Event::Eof) => break,
                Err(e) => bail!("Failed to parse xl/workbook.xml: {}", e),
                _ => {}
            }
            buf.clear();
        }
    }

    if let (Some(rid), Some(rels_bytes)) = (rel_id, entries.get("xl/_rels/workbook.xml.rels")) {
        let xml = String::from_utf8_lossy(rels_bytes);
        let mut reader = Reader::from_str(&xml);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                    if e.local_name().as_ref() == b"Relationship" =>
                {
                    let mut id = String::new();
                    let mut target = String::new();
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.unescape_value().unwrap_or_default().into_owned();
                        if key == b"Id" {
                            id = val;
                        } else if key == b"Target" {
                            target = val;
                        }
                    }
                    if id == rid && !target.is_empty() {
                        let clean = target.trim_start_matches('/');
                        let full = if clean.starts_with("xl/") {
                            clean.to_string()
                        } else {
                            format!("xl/{}", clean)
                        };
                        return Ok((sheet_name, full));
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => bail!("Failed to parse xl/_rels/workbook.xml.rels: {}", e),
                _ => {}
            }
            buf.clear();
        }
    }

    Ok((sheet_name, "xl/worksheets/sheet1.xml".to_string()))
}

fn parse_shared_strings(xml: &str) -> Result<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut current = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    current.clear();
                }
                b"t" if in_si => {
                    in_t = true;
                }
                _ => {}
            },
            Ok(Event::Text(e)) if in_si && in_t => {
                if let Ok(txt) = e.unescape() {
                    current.push_str(&txt);
                }
            }
            Ok(Event::CData(e)) if in_si && in_t => {
                current.push_str(&String::from_utf8_lossy(&e));
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"si" => {
                    in_si = false;
                    strings.push(std::mem::take(&mut current));
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => bail!("Failed to parse sharedStrings.xml: {}", e),
            _ => {}
        }
        buf.clear();
    }

    Ok(strings)
}

fn excel_col_ref_to_index(cell_ref: &str) -> Option<usize> {
    let mut col: usize = 0;
    let mut saw_letter = false;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            saw_letter = true;
            let val = (b.to_ascii_uppercase() - b'A') as usize + 1;
            col = col.checked_mul(26)?.checked_add(val)?;
        } else {
            break;
        }
    }
    if saw_letter && col > 0 {
        Some(col - 1)
    } else {
        None
    }
}

fn parse_worksheet_rows(xml: &str, shared_strings: &[String]) -> Result<Vec<Vec<String>>> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut in_row = false;
    let mut in_cell = false;
    let mut cell_col_idx: usize = 0;
    let mut next_col_idx: usize = 0;
    let mut cell_type = String::new();
    let mut in_v = false;
    let mut in_is = false;
    let mut in_t = false;
    let mut cell_text = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"row" => {
                    in_row = true;
                    current_row.clear();
                    next_col_idx = 0;
                }
                b"c" if in_row => {
                    in_cell = true;
                    cell_type.clear();
                    cell_text.clear();
                    in_v = false;
                    in_is = false;
                    in_t = false;
                    let mut explicit_col = None;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        let val = attr.unescape_value().unwrap_or_default();
                        if key == b"r" {
                            explicit_col = excel_col_ref_to_index(&val);
                        } else if key == b"t" {
                            cell_type = val.into_owned();
                        }
                    }
                    cell_col_idx = explicit_col.unwrap_or(next_col_idx);
                    next_col_idx = cell_col_idx + 1;
                }
                b"v" if in_cell => in_v = true,
                b"is" if in_cell => in_is = true,
                b"t" if in_cell && in_is => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(ref e)) if in_row && e.local_name().as_ref() == b"c" => {
                let mut explicit_col = None;
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == b"r" {
                        let val = attr.unescape_value().unwrap_or_default();
                        explicit_col = excel_col_ref_to_index(&val);
                    }
                }
                let col_idx = explicit_col.unwrap_or(next_col_idx);
                next_col_idx = col_idx + 1;
                if current_row.len() <= col_idx {
                    current_row.resize(col_idx + 1, String::new());
                }
            }
            Ok(Event::Text(e)) if in_cell && (in_v || (in_is && in_t)) => {
                if let Ok(txt) = e.unescape() {
                    cell_text.push_str(&txt);
                }
            }
            Ok(Event::CData(e)) if in_cell && (in_v || (in_is && in_t)) => {
                cell_text.push_str(&String::from_utf8_lossy(&e));
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"v" => in_v = false,
                b"t" => in_t = false,
                b"is" => in_is = false,
                b"c" if in_cell => {
                    in_cell = false;
                    let resolved = match cell_type.as_str() {
                        "s" => cell_text
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|idx| shared_strings.get(idx))
                            .cloned()
                            .unwrap_or_default(),
                        "b" => {
                            if cell_text.trim() == "1" {
                                "TRUE".to_string()
                            } else {
                                "FALSE".to_string()
                            }
                        }
                        _ => cell_text.clone(),
                    };
                    if current_row.len() <= cell_col_idx {
                        current_row.resize(cell_col_idx + 1, String::new());
                    }
                    current_row[cell_col_idx] = resolved;
                }
                b"row" if in_row => {
                    in_row = false;
                    rows.push(std::mem::take(&mut current_row));
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => bail!("Failed to parse worksheet XML: {}", e),
            _ => {}
        }
        buf.clear();
    }

    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ToolModelLink, ToolWorkStandardLink};
    use std::path::PathBuf;

    #[test]
    fn test_parse_real_tooltable_xlsx() -> Result<()> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tooltable")
            .join("tooltable.xlsx");
        if !path.exists() {
            return Ok(());
        }

        let parsed = parse_tool_table_xlsx(&path)?;
        assert_eq!(parsed.sheet_name, "List1");
        assert!(parsed.warnings.is_empty());
        assert_eq!(parsed.rows.len(), 6);

        let ja3943 = &parsed.rows[0];
        assert_eq!(ja3943.code, "JA3943");
        assert_eq!(ja3943.name, "Holder nut clamping BF2 JIG");
        assert!(ja3943.work_standards.is_empty());
        assert_eq!(ja3943.models, vec!["ENF-V2", "ENF-VQ", "ENF-VT2"]);
        assert_eq!(ja3943.process, "Repair / assembly");
        assert_eq!(ja3943.verification_status, "Work standard unassigned");
        assert_eq!(
            ja3943.evidence_source,
            "SM_ENF-V2_ENF-VT2_ENF-VQ_E (pp. 48)"
        );

        let jb2592 = &parsed.rows[2];
        assert_eq!(jb2592.code, "JB2592");
        assert_eq!(jb2592.work_standards, vec!["AFP20001"]);
        assert_eq!(jb2592.models.len(), 6);

        let jb4630 = &parsed.rows[3];
        assert_eq!(jb4630.code, "JB4630");
        assert_eq!(jb4630.work_standards, vec!["AWA20002"]);
        assert_eq!(jb4630.models.len(), 18);

        let jb5464 = &parsed.rows[5];
        assert_eq!(jb5464.code, "JB5464");
        assert_eq!(jb5464.work_standards, vec!["AAB20001"]);
        assert_eq!(jb5464.models.len(), 18);
        Ok(())
    }

    #[test]
    fn test_export_csv_escaping_and_bom() -> Result<()> {
        let tmp = std::env::temp_dir().join("jigs_tools_csv_export_test.csv");
        let tools = vec![Tool {
            id: 1,
            code: "JA3943".into(),
            name: "Holder \"BF2\", Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            process: "Repair / assembly".into(),
            verification_status: "Work standard unassigned".into(),
            evidence_source: "SM_ENF (pp. 48)".into(),
            image_path: None,
            image_paths: vec![],
            unit_cost_cents: 12500,
            central_qty: 2,
            central_location: "A-01".into(),
            min_central_qty: 1,
            workbench_qty: 1,
            work_standards: vec![ToolWorkStandardLink {
                work_standard_id: 1,
                work_standard_code: "AFP20001".into(),
                work_standard_title: "AFP20001".into(),
                required_qty: 1,
            }],
            models: vec![
                ToolModelLink {
                    model_id: 1,
                    model_code: "ENF-V2".into(),
                    model_name: "ENF-V2".into(),
                },
                ToolModelLink {
                    model_id: 2,
                    model_code: "ENF-VQ".into(),
                    model_name: "ENF-VQ".into(),
                },
            ],
            created_at: String::new(),
            updated_at: String::new(),
        }];

        export_filtered_tools_csv(&tmp, &tools)?;
        let raw = fs::read(&tmp)?;

        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = std::str::from_utf8(&raw[3..])?;
        assert!(text.starts_with("Reference,Work Standard,Models,Tool Name / Description,"));
        assert!(text.contains("\"ENF-V2, ENF-VQ\""));
        assert!(text.contains("\"Holder \"\"BF2\"\", Jig\""));
        assert!(text.contains("$125.00"));
        assert!(text.contains("$375.00"));

        // Verify CSV round-trip import
        let parsed = parse_tool_table_file(&tmp)?;
        let _ = fs::remove_file(&tmp);
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(parsed.rows[0].code, "JA3943");
        assert_eq!(parsed.rows[0].name, "Holder \"BF2\", Jig");
        assert_eq!(parsed.rows[0].work_standards, vec!["AFP20001"]);
        assert_eq!(parsed.rows[0].models, vec!["ENF-V2", "ENF-VQ"]);
        assert_eq!(parsed.rows[0].unit_cost_cents, Some(12500));
        Ok(())
    }
}
