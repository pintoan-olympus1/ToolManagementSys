use std::fmt;

/// Formats an integer cent value as a dollar currency string (e.g. `1250` -> `"$12.50"`).
pub fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let dollars = abs / 100;
    let rem = abs % 100;
    format!("{}${}.{:02}", sign, format_thousands(dollars), rem)
}

fn format_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().enumerate() {
        if idx > 0 && (s.len() - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Parses a user-entered currency string (e.g. `"12.50"`, `"$12.5"`, `"12"`) into non-negative integer cents.
pub fn parse_dollars_to_cents(input: &str) -> Result<i64, String> {
    let cleaned = input.trim().trim_start_matches('$').replace(',', "");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return Ok(0);
    }
    if cleaned.starts_with('-') {
        return Err("Cost cannot be negative".to_string());
    }
    let parts: Vec<&str> = cleaned.split('.').collect();
    match parts.len() {
        1 => {
            let dollars: i64 = parts[0]
                .parse()
                .map_err(|_| format!("Invalid cost '{}'", input.trim()))?;
            dollars
                .checked_mul(100)
                .ok_or_else(|| "Cost is too large".to_string())
        }
        2 => {
            let whole_str = if parts[0].is_empty() { "0" } else { parts[0] };
            let dollars: i64 = whole_str
                .parse()
                .map_err(|_| format!("Invalid cost '{}'", input.trim()))?;
            let frac_str = parts[1];
            if !frac_str.chars().all(|c| c.is_ascii_digit()) {
                return Err(format!("Invalid cost '{}'", input.trim()));
            }
            let cents_part: i64 = match frac_str.len() {
                0 => 0,
                1 => frac_str.parse::<i64>().unwrap() * 10,
                2 => frac_str.parse::<i64>().unwrap(),
                _ => {
                    // Round to nearest cent using 3rd fractional digit
                    let base: i64 = frac_str[..2].parse().unwrap();
                    let third: i64 = frac_str[2..3].parse().unwrap();
                    if third >= 5 {
                        base + 1
                    } else {
                        base
                    }
                }
            };
            dollars
                .checked_mul(100)
                .and_then(|v| v.checked_add(cents_part))
                .ok_or_else(|| "Cost is too large".to_string())
        }
        _ => Err(format!("Invalid cost '{}'", input.trim())),
    }
}

/// Formats integer cents as an editable plain decimal string (e.g., `1250` -> `"12.50"`).
pub fn cents_to_editable_string(cents: i64) -> String {
    let abs = cents.unsigned_abs();
    format!("{}.{:02}", abs / 100, abs % 100)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    Jig,
    Fixture,
    HandTool,
    TorqueTool,
    Gauge,
    Consumable,
    Other,
}

impl ToolCategory {
    pub const ALL: &'static [ToolCategory] = &[
        ToolCategory::Jig,
        ToolCategory::Fixture,
        ToolCategory::HandTool,
        ToolCategory::TorqueTool,
        ToolCategory::Gauge,
        ToolCategory::Consumable,
        ToolCategory::Other,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ToolCategory::Jig => "Jig",
            ToolCategory::Fixture => "Fixture",
            ToolCategory::HandTool => "Hand Tool",
            ToolCategory::TorqueTool => "Torque Tool",
            ToolCategory::Gauge => "Gauge",
            ToolCategory::Consumable => "Consumable",
            ToolCategory::Other => "Other",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "Jig" => ToolCategory::Jig,
            "Fixture" => ToolCategory::Fixture,
            "Hand Tool" => ToolCategory::HandTool,
            "Torque Tool" => ToolCategory::TorqueTool,
            "Gauge" => ToolCategory::Gauge,
            "Consumable" => ToolCategory::Consumable,
            _ => ToolCategory::Other,
        }
    }
}

impl fmt::Display for ToolCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementType {
    CentralToWorkbench,
    WorkbenchToCentral,
    WorkbenchToWorkbench,
    CentralRestock,
    CentralAdjustment,
}

impl MovementType {
    pub const ALL: &'static [MovementType] = &[
        MovementType::CentralToWorkbench,
        MovementType::WorkbenchToCentral,
        MovementType::WorkbenchToWorkbench,
        MovementType::CentralRestock,
        MovementType::CentralAdjustment,
    ];

    pub fn as_db_str(&self) -> &'static str {
        match self {
            MovementType::CentralToWorkbench => "CENTRAL_TO_WORKBENCH",
            MovementType::WorkbenchToCentral => "WORKBENCH_TO_CENTRAL",
            MovementType::WorkbenchToWorkbench => "WORKBENCH_TO_WORKBENCH",
            MovementType::CentralRestock => "CENTRAL_RESTOCK",
            MovementType::CentralAdjustment => "CENTRAL_ADJUSTMENT",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "CENTRAL_TO_WORKBENCH" => MovementType::CentralToWorkbench,
            "WORKBENCH_TO_CENTRAL" => MovementType::WorkbenchToCentral,
            "WORKBENCH_TO_WORKBENCH" => MovementType::WorkbenchToWorkbench,
            "CENTRAL_RESTOCK" => MovementType::CentralRestock,
            "CENTRAL_ADJUSTMENT" => MovementType::CentralAdjustment,
            _ => MovementType::CentralAdjustment,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            MovementType::CentralToWorkbench => "Central -> Workbench",
            MovementType::WorkbenchToCentral => "Workbench -> Central",
            MovementType::WorkbenchToWorkbench => "Workbench -> Workbench",
            MovementType::CentralRestock => "Central Restock",
            MovementType::CentralAdjustment => "Central Adjustment",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    InternalTransfer,
    PurchaseRestock,
}

impl RequestKind {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            RequestKind::InternalTransfer => "INTERNAL_TRANSFER",
            RequestKind::PurchaseRestock => "PURCHASE_RESTOCK",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "INTERNAL_TRANSFER" => RequestKind::InternalTransfer,
            _ => RequestKind::PurchaseRestock,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            RequestKind::InternalTransfer => "Internal Transfer",
            RequestKind::PurchaseRestock => "Purchase / Restock",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestPriority {
    Low,
    Normal,
    High,
    Urgent,
}

impl RequestPriority {
    pub const ALL: &'static [RequestPriority] = &[
        RequestPriority::Low,
        RequestPriority::Normal,
        RequestPriority::High,
        RequestPriority::Urgent,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            RequestPriority::Low => "Low",
            RequestPriority::Normal => "Normal",
            RequestPriority::High => "High",
            RequestPriority::Urgent => "Urgent",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "Low" => RequestPriority::Low,
            "High" => RequestPriority::High,
            "Urgent" => RequestPriority::Urgent,
            _ => RequestPriority::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestStatus {
    Pending,
    Ordered,
    Fulfilled,
    Received,
    Cancelled,
}

impl RequestStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RequestStatus::Pending => "Pending",
            RequestStatus::Ordered => "Ordered",
            RequestStatus::Fulfilled => "Fulfilled",
            RequestStatus::Received => "Received",
            RequestStatus::Cancelled => "Cancelled",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "Ordered" => RequestStatus::Ordered,
            "Fulfilled" => RequestStatus::Fulfilled,
            "Received" => RequestStatus::Received,
            "Cancelled" => RequestStatus::Cancelled,
            _ => RequestStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertLevel {
    OutOfStock,
    LowStock,
}

/// Splits a comma/semicolon/newline-separated string into normalized, deduplicated tokens.
/// Ignores blank entries and placeholder values (`Unassigned`, `None`, `N/A`, `NA`, `-`).
/// Deduplicates case-insensitively while preserving first-seen display casing and order.
pub fn parse_comma_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in raw.split(|c| c == ',' || c == ';' || c == '\n' || c == '\r') {
        let token = part.trim().trim_matches('"').trim();
        if token.is_empty()
            || token.eq_ignore_ascii_case("unassigned")
            || token.eq_ignore_ascii_case("none")
            || token.eq_ignore_ascii_case("n/a")
            || token.eq_ignore_ascii_case("na")
            || token == "-"
        {
            continue;
        }
        let key = token.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(token.to_string());
        }
    }
    out
}

/// Joins normalized list tokens as a clean comma-separated string (`"ITEM1, ITEM2"`).
pub fn format_comma_list(items: &[String]) -> String {
    items.join(", ")
}

/// Merges incoming tokens into an existing list, preserving order and deduplicating case-insensitively.
pub fn merge_comma_lists(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut combined = String::new();
    for item in existing.iter().chain(incoming.iter()) {
        if !combined.is_empty() {
            combined.push(',');
        }
        combined.push_str(item);
    }
    parse_comma_list(&combined)
}

/// Returns true if `list` contains `needle` (ASCII case-insensitive, trimmed).
pub fn contains_token_ci(list: &[String], needle: &str) -> bool {
    let target = needle.trim();
    if target.is_empty() {
        return false;
    }
    list.iter().any(|s| s.eq_ignore_ascii_case(target))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum WorkStandardFilter {
    #[default]
    All,
    Unassigned,
    Specific(String),
}

impl WorkStandardFilter {
    pub fn specific_code(&self) -> Option<&str> {
        match self {
            WorkStandardFilter::Specific(code) => Some(code.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Tool {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub category: ToolCategory,
    pub description: String,
    pub image_path: Option<String>,
    pub image_paths: Vec<String>,
    pub unit_cost_cents: i64,
    pub central_qty: i64,
    pub central_location: String,
    pub min_central_qty: i64,
    pub workbench_qty: i64,
    pub work_standards: Vec<String>,
    pub models: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Tool {
    pub fn total_qty(&self) -> i64 {
        self.central_qty + self.workbench_qty
    }

    pub fn total_value_cents(&self) -> i64 {
        self.total_qty() * self.unit_cost_cents
    }

    #[cfg(test)]
    pub fn central_value_cents(&self) -> i64 {
        self.central_qty * self.unit_cost_cents
    }

    pub fn alert_level(&self) -> Option<AlertLevel> {
        if self.central_qty <= 0 {
            Some(AlertLevel::OutOfStock)
        } else if self.central_qty <= self.min_central_qty {
            Some(AlertLevel::LowStock)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ToolFilter {
    pub search: String,
    pub model: Option<String>,
    pub work_standard: WorkStandardFilter,
    pub tool_id: Option<i64>,
    pub category: Option<String>,
    pub low_stock_only: bool,
}

#[derive(Debug, Clone)]
pub struct ToolInput {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub category: ToolCategory,
    pub description: String,
    pub image_path: Option<String>,
    pub image_paths: Vec<String>,
    pub unit_cost_cents: i64,
    pub central_qty: i64,
    pub central_location: String,
    pub min_central_qty: i64,
    pub work_standards: Vec<String>,
    pub models: Vec<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CentralStorage {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub location_area: String,
    pub tool_count: i64,
    pub created_at: String,
}

/// Structured Central Storage coordinate: `<Location>-<Drawer>-<Column>-<Line>`,
/// e.g. `SCA050-01-02-05` (Storage SCA050 • Drawer 1 • Column 2 • Line 5 front to back).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CentralPosition {
    pub location: String,
    pub drawer: u32,
    pub column: u32,
    pub line: u32,
}

impl CentralPosition {
    pub fn format_code(&self) -> String {
        let loc = self.location.trim().to_ascii_uppercase();
        if loc.is_empty() {
            return String::new();
        }
        format!(
            "{}-{:02}-{:02}-{:02}",
            loc,
            self.drawer.clamp(1, 99),
            self.column.clamp(1, 99),
            self.line.clamp(1, 99)
        )
    }

    pub fn describe(&self) -> String {
        let loc = self.location.trim().to_ascii_uppercase();
        format!(
            "Storage {} • Drawer {} • Column {} • Line {} (front to back)",
            loc,
            self.drawer.clamp(1, 99),
            self.column.clamp(1, 99),
            self.line.clamp(1, 99)
        )
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut parts = trimmed.rsplitn(4, '-');
        let line_s = parts.next()?;
        let col_s = parts.next()?;
        let drw_s = parts.next()?;
        let loc_s = parts.next()?.trim();
        if loc_s.is_empty() {
            return None;
        }
        if !line_s.bytes().all(|b| b.is_ascii_digit())
            || !col_s.bytes().all(|b| b.is_ascii_digit())
            || !drw_s.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let drawer: u32 = drw_s.parse().ok()?;
        let column: u32 = col_s.parse().ok()?;
        let line: u32 = line_s.parse().ok()?;
        if !(1..=99).contains(&drawer) || !(1..=99).contains(&column) || !(1..=99).contains(&line) {
            return None;
        }
        Some(Self {
            location: loc_s.to_ascii_uppercase(),
            drawer,
            column,
            line,
        })
    }
}

/// Structured Workbench-in-use coordinate: `<Location>-<Drawer>`,
/// e.g. `WSB001-02` (Workbench WSB001 • Drawer 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbenchPosition {
    pub location: String,
    pub drawer: u32,
}

impl WorkbenchPosition {
    pub fn format_code(&self) -> String {
        let loc = self.location.trim().to_ascii_uppercase();
        if loc.is_empty() || self.drawer == 0 {
            return String::new();
        }
        format!("{}-{:02}", loc, self.drawer.clamp(1, 99))
    }

    pub fn describe(&self) -> String {
        let loc = self.location.trim().to_ascii_uppercase();
        format!("Workbench {} • Drawer {}", loc, self.drawer.clamp(1, 99))
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || CentralPosition::parse(trimmed).is_some() {
            return None;
        }
        let (loc_s, drw_s) = trimmed.rsplit_once('-')?;
        let loc_s = loc_s.trim();
        if loc_s.is_empty() || !drw_s.bytes().all(|b| b.is_ascii_digit()) || drw_s.is_empty() {
            return None;
        }
        // Reject 3-part trailing numeric coordinates (e.g. LOC-01-02)
        if let Some((_, prev)) = loc_s.rsplit_once('-') {
            if !prev.is_empty() && prev.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        let drawer: u32 = drw_s.parse().ok()?;
        if !(1..=99).contains(&drawer) {
            return None;
        }
        Some(Self {
            location: loc_s.to_ascii_uppercase(),
            drawer,
        })
    }
}

pub const EXJIG_PREFIX: &str = "EXJIG";

/// Extracts the positive sequence number from an `EXJIGxxx` reference (case-insensitive).
pub fn parse_exjig_number(code: &str) -> Option<u32> {
    let trimmed = code.trim();
    if trimmed.len() <= EXJIG_PREFIX.len() {
        return None;
    }
    let (prefix, rest) = trimmed.split_at(EXJIG_PREFIX.len());
    if !prefix.eq_ignore_ascii_case(EXJIG_PREFIX) {
        return None;
    }
    if !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = rest.parse().ok()?;
    if n == 0 {
        None
    } else {
        Some(n)
    }
}

/// Formats a 1-based sequence number as `EXJIG001`..`EXJIG999` (expanding to 4+ digits for `1000+`).
pub fn format_exjig_code(seq: u32) -> String {
    format!("{}{:03}", EXJIG_PREFIX, seq.max(1))
}

/// Suggests the next available `SCAxxx` code (starting at `SCA050`, then `SCA051`, ...).
pub fn next_central_storage_code(existing: &[CentralStorage]) -> String {
    let mut max_num: Option<u32> = None;
    for cs in existing {
        let up = cs.code.trim().to_ascii_uppercase();
        if let Some(rest) = up.strip_prefix("SCA") {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u32>() {
                    max_num = Some(max_num.map_or(n, |cur| cur.max(n)));
                }
            }
        }
    }
    let next = match max_num {
        Some(n) => n + 1,
        None => 50,
    };
    format!("SCA{:03}", next)
}

/// Suggests the next available `WSBxxx` code (starting at `WSB001`, then `WSB002`, ...).
pub fn next_workbench_code(existing: &[Workbench]) -> String {
    let mut max_num: u32 = 0;
    for wb in existing {
        let up = wb.code.trim().to_ascii_uppercase();
        if let Some(rest) = up.strip_prefix("WSB") {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u32>() {
                    max_num = max_num.max(n);
                }
            }
        }
    }
    format!("WSB{:03}", max_num + 1)
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Workbench {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub location_area: String,
    pub total_units: i64,
    pub total_value_cents: i64,
    pub created_at: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct WorkbenchStockItem {
    pub workbench_id: i64,
    pub workbench_code: String,
    pub workbench_name: String,
    pub tool_id: i64,
    pub tool_code: String,
    pub tool_name: String,
    pub tool_category: ToolCategory,
    pub image_path: Option<String>,
    pub unit_cost_cents: i64,
    pub quantity: i64,
    pub position: String,
}

impl WorkbenchStockItem {
    pub fn total_value_cents(&self) -> i64 {
        self.quantity * self.unit_cost_cents
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct StockMovement {
    pub id: i64,
    pub tool_id: i64,
    pub tool_code: String,
    pub tool_name: String,
    pub movement_type: MovementType,
    pub from_workbench_id: Option<i64>,
    pub from_workbench_code: Option<String>,
    pub to_workbench_id: Option<i64>,
    pub to_workbench_code: Option<String>,
    pub quantity: i64,
    pub reference_request_id: Option<i64>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ToolRequest {
    pub id: i64,
    pub request_kind: RequestKind,
    pub tool_id: Option<i64>,
    pub tool_code: Option<String>,
    pub tool_name: Option<String>,
    pub tool_central_qty: Option<i64>,
    pub new_tool_code: Option<String>,
    pub new_tool_name: Option<String>,
    pub workbench_id: Option<i64>,
    pub workbench_code: Option<String>,
    pub workbench_name: Option<String>,
    pub quantity: i64,
    pub estimated_unit_cost_cents: i64,
    pub priority: RequestPriority,
    pub status: RequestStatus,
    pub requester_note: String,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

impl ToolRequest {
    pub fn display_tool_code(&self) -> &str {
        self.tool_code
            .as_deref()
            .or(self.new_tool_code.as_deref())
            .unwrap_or("NEW")
    }

    pub fn display_tool_name(&self) -> &str {
        self.tool_name
            .as_deref()
            .or(self.new_tool_name.as_deref())
            .unwrap_or("Unnamed Tool")
    }

    pub fn total_estimated_cost_cents(&self) -> i64 {
        self.quantity * self.estimated_unit_cost_cents
    }
}

#[derive(Debug, Clone, Default)]
pub struct DashboardStats {
    pub total_tools: i64,
    pub central_units: i64,
    pub workbench_units: i64,
    pub total_value_cents: i64,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub pending_requests_count: i64,
}

impl DashboardStats {
    pub fn total_alert_count(&self) -> i64 {
        self.low_stock_count + self.out_of_stock_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_cents() {
        assert_eq!(format_cents(0), "$0.00");
        assert_eq!(format_cents(1250), "$12.50");
        assert_eq!(format_cents(1234567), "$12,345.67");
        assert_eq!(format_cents(-505), "-$5.05");
    }

    #[test]
    fn test_parse_dollars_to_cents() {
        assert_eq!(parse_dollars_to_cents("12.50").unwrap(), 1250);
        assert_eq!(parse_dollars_to_cents("$1,234.5").unwrap(), 123450);
        assert_eq!(parse_dollars_to_cents("42").unwrap(), 4200);
        assert_eq!(parse_dollars_to_cents(".75").unwrap(), 75);
        assert_eq!(parse_dollars_to_cents("").unwrap(), 0);
        assert!(parse_dollars_to_cents("-5.00").is_err());
        assert!(parse_dollars_to_cents("abc").is_err());
    }

    #[test]
    fn test_tool_derived_metrics_and_alerts() {
        let mut tool = Tool {
            id: 1,
            code: "JIG-01".into(),
            name: "Test Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: vec![],
            unit_cost_cents: 1500,
            central_qty: 2,
            central_location: "A-01".into(),
            min_central_qty: 2,
            workbench_qty: 3,
            work_standards: vec![],
            models: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert_eq!(tool.total_qty(), 5);
        assert_eq!(tool.central_value_cents(), 3000);
        assert_eq!(tool.total_value_cents(), 7500);
        assert_eq!(tool.alert_level(), Some(AlertLevel::LowStock));

        tool.central_qty = 0;
        assert_eq!(tool.alert_level(), Some(AlertLevel::OutOfStock));

        tool.central_qty = 3;
        assert_eq!(tool.alert_level(), None);
    }

    #[test]
    fn test_central_and_workbench_position_format_and_parse() {
        let cp = CentralPosition {
            location: "sca050".into(),
            drawer: 1,
            column: 2,
            line: 5,
        };
        let cp_norm = CentralPosition {
            location: "SCA050".into(),
            drawer: 1,
            column: 2,
            line: 5,
        };
        assert_eq!(cp.format_code(), "SCA050-01-02-05");
        assert_eq!(
            cp.describe(),
            "Storage SCA050 • Drawer 1 • Column 2 • Line 5 (front to back)"
        );
        assert_eq!(CentralPosition::parse("SCA050-01-02-05"), Some(cp_norm.clone()));
        assert_eq!(CentralPosition::parse("sca050-1-2-5"), Some(cp_norm));
        assert_eq!(CentralPosition::parse("SCA050-01"), None);
        assert_eq!(CentralPosition::parse("SCA050-00-02-05"), None);
        assert_eq!(CentralPosition::parse("Rack A-01"), None);

        let wp = WorkbenchPosition {
            location: "wsb001".into(),
            drawer: 2,
        };
        let wp_norm = WorkbenchPosition {
            location: "WSB001".into(),
            drawer: 2,
        };
        assert_eq!(wp.format_code(), "WSB001-02");
        assert_eq!(wp.describe(), "Workbench WSB001 • Drawer 2");
        assert_eq!(WorkbenchPosition::parse("WSB001-02"), Some(wp_norm));
        // Must reject 4-part central coordinates and 3-part numeric suffixes
        assert_eq!(WorkbenchPosition::parse("SCA050-01-02-05"), None);
        assert_eq!(WorkbenchPosition::parse("SCA050-01-02"), None);
        assert_eq!(WorkbenchPosition::parse("WSB001-00"), None);

        let storages = vec![
            CentralStorage {
                id: 1,
                code: "SCA050".into(),
                name: "Central 50".into(),
                location_area: String::new(),
                tool_count: 0,
                created_at: String::new(),
            },
            CentralStorage {
                id: 2,
                code: "SCA051".into(),
                name: "Central 51".into(),
                location_area: String::new(),
                tool_count: 0,
                created_at: String::new(),
            },
        ];
        assert_eq!(next_central_storage_code(&[]), "SCA050");
        assert_eq!(next_central_storage_code(&storages), "SCA052");

        let benches = vec![Workbench {
            id: 1,
            code: "WSB001".into(),
            name: "Bench 1".into(),
            location_area: String::new(),
            total_units: 0,
            total_value_cents: 0,
            created_at: String::new(),
        }];
        assert_eq!(next_workbench_code(&[]), "WSB001");
        assert_eq!(next_workbench_code(&benches), "WSB002");
    }

    #[test]
    fn test_exjig_parse_and_format() {
        assert_eq!(parse_exjig_number("EXJIG001"), Some(1));
        assert_eq!(parse_exjig_number("exjig12"), Some(12));
        assert_eq!(parse_exjig_number("EXJIG1000"), Some(1000));
        assert_eq!(parse_exjig_number("EXJIG000"), None);
        assert_eq!(parse_exjig_number("EXJIG"), None);
        assert_eq!(parse_exjig_number("EXJIG-01"), None);
        assert_eq!(parse_exjig_number("JC4081"), None);

        assert_eq!(format_exjig_code(1), "EXJIG001");
        assert_eq!(format_exjig_code(12), "EXJIG012");
        assert_eq!(format_exjig_code(999), "EXJIG999");
        assert_eq!(format_exjig_code(1000), "EXJIG1000");
    }

    #[test]
    fn test_parse_format_and_merge_comma_list() {
        assert_eq!(
            parse_comma_list(" AFP20001, awa20002; AFP20001 , Unassigned, None, N/A, -, \"BF-H190\"\nENF-V2 "),
            vec!["AFP20001", "awa20002", "BF-H190", "ENF-V2"]
        );
        assert!(parse_comma_list("  , ; - , unassigned ").is_empty());
        assert_eq!(
            format_comma_list(&["WS-001".into(), "WS-002".into()]),
            "WS-001, WS-002"
        );
        assert_eq!(
            merge_comma_lists(
                &["ENF-V2".into(), "BF-H190".into()],
                &["bf-h190".into(), "GIF-HQ190".into()]
            ),
            vec!["ENF-V2", "BF-H190", "GIF-HQ190"]
        );
        assert!(contains_token_ci(&["ENF-V2".into(), "BF-H190".into()], "enf-v2"));
        assert!(!contains_token_ci(&["ENF-V20".into()], "ENF-V2"));
    }
}
