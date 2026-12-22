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

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ProductModel {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: String,
    pub work_standard_ids: Vec<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct WorkStandard {
    pub id: i64,
    pub code: String,
    pub title: String,
    pub description: String,
    pub model_ids: Vec<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct ToolWorkStandardLink {
    pub work_standard_id: i64,
    pub work_standard_code: String,
    pub work_standard_title: String,
    pub required_qty: i64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ToolModelLink {
    pub model_id: i64,
    pub model_code: String,
    pub model_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkStandardFilter {
    #[default]
    All,
    Unassigned,
    Specific(i64),
}

impl WorkStandardFilter {
    pub fn specific_id(self) -> Option<i64> {
        match self {
            WorkStandardFilter::Specific(id) => Some(id),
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
    pub process: String,
    pub verification_status: String,
    pub evidence_source: String,
    pub image_path: Option<String>,
    pub image_paths: Vec<String>,
    pub unit_cost_cents: i64,
    pub central_qty: i64,
    pub central_location: String,
    pub min_central_qty: i64,
    pub workbench_qty: i64,
    pub work_standards: Vec<ToolWorkStandardLink>,
    pub models: Vec<ToolModelLink>,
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

    pub fn required_qty_for_ws(&self, work_standard_id: i64) -> Option<i64> {
        self.work_standards
            .iter()
            .find(|l| l.work_standard_id == work_standard_id)
            .map(|l| l.required_qty)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ToolFilter {
    pub search: String,
    pub model_id: Option<i64>,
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
    pub process: String,
    pub verification_status: String,
    pub evidence_source: String,
    pub image_path: Option<String>,
    pub image_paths: Vec<String>,
    pub unit_cost_cents: i64,
    pub central_qty: i64,
    pub central_location: String,
    pub min_central_qty: i64,
    /// Pairs of `(work_standard_id, required_qty)`
    pub work_standard_links: Vec<(i64, i64)>,
    /// Direct model links (`tool_models`)
    pub model_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Workbench {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub location_area: String,
    pub default_model_id: Option<i64>,
    pub default_model_code: Option<String>,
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
    pub work_standard_id: Option<i64>,
    pub work_standard_code: Option<String>,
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
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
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
}
