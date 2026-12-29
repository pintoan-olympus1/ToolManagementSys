use std::collections::HashMap;
use std::path::Path;
use std::sync::Once;

use anyhow::{anyhow, bail, Context, Result};
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

static SQLITE_INIT: Once = Once::new();

fn ensure_sqlite_initialized() -> Result<()> {
    let mut init_rc = 0;
    SQLITE_INIT.call_once(|| {
        // Pre-built Windows sqlite3.dll (e.g. from Python) may be built with SQLITE_OMIT_AUTOINIT.
        init_rc = unsafe { rusqlite::ffi::sqlite3_initialize() };
    });
    if init_rc != 0 {
        bail!("sqlite3_initialize failed with code {}", init_rc);
    }
    Ok(())
}

use crate::excel_io::{ImportSummary, ImportedToolRow};
use crate::models::{
    contains_token_ci, format_comma_list, format_exjig_code, merge_comma_lists, parse_comma_list,
    parse_exjig_number, CentralPosition, CentralStorage, DashboardStats, MovementType, RequestKind,
    RequestPriority, RequestStatus, StockMovement, Tool, ToolCategory, ToolFilter, ToolInput,
    ToolRequest, WorkStandardFilter, Workbench, WorkbenchStockItem,
};

pub struct Database {
    conn: Connection,
}

fn now_timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        ensure_sqlite_initialized()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create DB directory {:?}", parent))?;
        }
        let conn =
            Connection::open(path).with_context(|| format!("Failed to open DB at {:?}", path))?;
        let db = Self { conn };
        db.configure_pragmas(true)?;
        db.init_schema()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        ensure_sqlite_initialized()?;
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.configure_pragmas(false)?;
        db.init_schema()?;
        Ok(db)
    }

    fn configure_pragmas(&self, enable_wal: bool) -> Result<()> {
        self.conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if enable_wal {
            self.conn
                .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        }
        Ok(())
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS tools (
                id                  INTEGER PRIMARY KEY AUTOINCREMENT,
                code                TEXT NOT NULL UNIQUE,
                name                TEXT NOT NULL,
                category            TEXT NOT NULL DEFAULT 'Jig',
                description         TEXT NOT NULL DEFAULT '',
                work_standards_text TEXT NOT NULL DEFAULT '',
                models_text         TEXT NOT NULL DEFAULT '',
                image_path          TEXT,
                unit_cost_cents     INTEGER NOT NULL DEFAULT 0,
                central_qty         INTEGER NOT NULL DEFAULT 0,
                central_location    TEXT NOT NULL DEFAULT '',
                min_central_qty     INTEGER NOT NULL DEFAULT 1,
                created_at          TEXT NOT NULL,
                updated_at          TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS central_storages (
                id            INTEGER PRIMARY KEY AUTOINCREMENT,
                code          TEXT NOT NULL UNIQUE,
                name          TEXT NOT NULL DEFAULT '',
                location_area TEXT NOT NULL DEFAULT '',
                created_at    TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS workbenches (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                code             TEXT NOT NULL UNIQUE,
                name             TEXT NOT NULL,
                location_area    TEXT NOT NULL DEFAULT '',
                created_at       TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS workbench_stock (
                workbench_id INTEGER NOT NULL REFERENCES workbenches(id) ON DELETE CASCADE,
                tool_id      INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                quantity     INTEGER NOT NULL DEFAULT 0,
                position     TEXT NOT NULL DEFAULT '',
                PRIMARY KEY (workbench_id, tool_id)
            );

            CREATE TABLE IF NOT EXISTS tool_requests (
                id                        INTEGER PRIMARY KEY AUTOINCREMENT,
                request_kind              TEXT NOT NULL,
                tool_id                   INTEGER REFERENCES tools(id) ON DELETE SET NULL,
                new_tool_code             TEXT,
                new_tool_name             TEXT,
                workbench_id              INTEGER REFERENCES workbenches(id) ON DELETE SET NULL,
                quantity                  INTEGER NOT NULL,
                estimated_unit_cost_cents INTEGER NOT NULL DEFAULT 0,
                priority                  TEXT NOT NULL DEFAULT 'Normal',
                status                    TEXT NOT NULL DEFAULT 'Pending',
                requester_note            TEXT NOT NULL DEFAULT '',
                created_at                TEXT NOT NULL,
                resolved_at               TEXT
            );

            CREATE TABLE IF NOT EXISTS stock_movements (
                id                   INTEGER PRIMARY KEY AUTOINCREMENT,
                tool_id              INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                movement_type        TEXT NOT NULL,
                from_workbench_id    INTEGER REFERENCES workbenches(id) ON DELETE SET NULL,
                to_workbench_id      INTEGER REFERENCES workbenches(id) ON DELETE SET NULL,
                quantity             INTEGER NOT NULL,
                reference_request_id INTEGER REFERENCES tool_requests(id) ON DELETE SET NULL,
                notes                TEXT NOT NULL DEFAULT '',
                created_at           TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS label_quick_reasons (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                reason     TEXT NOT NULL UNIQUE,
                sort_order INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS tool_images (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                tool_id    INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                image_path TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            DROP TABLE IF EXISTS tool_work_standards;
            DROP TABLE IF EXISTS tool_models;
            DROP TABLE IF EXISTS model_work_standards;

            CREATE INDEX IF NOT EXISTS idx_tools_code ON tools(code);
            CREATE INDEX IF NOT EXISTS idx_tools_central_qty ON tools(central_qty);
            CREATE INDEX IF NOT EXISTS idx_ws_stock_tool ON workbench_stock(tool_id);
            CREATE INDEX IF NOT EXISTS idx_movements_tool ON stock_movements(tool_id);
            CREATE INDEX IF NOT EXISTS idx_movements_created ON stock_movements(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_requests_status ON tool_requests(status);
            CREATE INDEX IF NOT EXISTS idx_tool_images_tool ON tool_images(tool_id, sort_order, id);
            ",
        )?;
        // Lightweight column check so existing DB files open cleanly (no data backfill migration)
        {
            let mut col_stmt = self.conn.prepare("PRAGMA table_info(tools)")?;
            let existing_cols: std::collections::HashSet<String> = col_stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<_, _>>()?;
            for col_name in ["work_standards_text", "models_text"] {
                if !existing_cols.contains(col_name) {
                    self.conn.execute(
                        &format!(
                            "ALTER TABLE tools ADD COLUMN {} TEXT NOT NULL DEFAULT ''",
                            col_name
                        ),
                        [],
                    )?;
                }
            }
        }
        // Non-destructive column migration for workbench_stock.position (WSBxxx-DD)
        {
            let mut ws_col_stmt = self.conn.prepare("PRAGMA table_info(workbench_stock)")?;
            let ws_cols: std::collections::HashSet<String> = ws_col_stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<_, _>>()?;
            if !ws_cols.contains("position") {
                self.conn.execute(
                    "ALTER TABLE workbench_stock ADD COLUMN position TEXT NOT NULL DEFAULT ''",
                    [],
                )?;
            }
        }
        // Migrate legacy single tools.image_path values into tool_images
        self.conn.execute(
            "INSERT INTO tool_images (tool_id, image_path, sort_order, created_at)
             SELECT t.id, t.image_path, 0, t.updated_at
             FROM tools t
             WHERE t.image_path IS NOT NULL
               AND TRIM(t.image_path) != ''
               AND NOT EXISTS (
                   SELECT 1 FROM tool_images ti WHERE ti.tool_id = t.id
               )",
            [],
        )?;
        self.ensure_default_quick_reasons()?;
        self.ensure_default_central_storages()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Central Storage Locations CRUD (e.g. SCA050, SCA051, ...)
    // -------------------------------------------------------------------------

    fn ensure_default_central_storages(&self) -> Result<()> {
        let now = now_timestamp();
        // Auto-register any storage prefixes already present in structured central_location values
        let existing_locs: Vec<String> = {
            let mut s = self
                .conn
                .prepare("SELECT DISTINCT central_location FROM tools WHERE TRIM(central_location) != ''")?;
            let rows = s
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };
        for raw in existing_locs {
            if let Some(cp) = CentralPosition::parse(&raw) {
                let code = cp.location.to_ascii_uppercase();
                let default_name = format!("Central Storage {}", code);
                self.conn.execute(
                    "INSERT OR IGNORE INTO central_storages (code, name, location_area, created_at)
                     VALUES (?1, ?2, '', ?3)",
                    params![code, default_name, now],
                )?;
            }
        }

        let count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM central_storages", [], |r| r.get(0))?;
        if count == 0 && self.get_setting("central_storages_v1_seeded")?.is_none() {
            self.conn.execute(
                "INSERT OR IGNORE INTO central_storages (code, name, location_area, created_at)
                 VALUES ('SCA050', 'Central Storage 050', '', ?1)",
                params![now],
            )?;
            self.set_setting("central_storages_v1_seeded", "1")?;
        }
        Ok(())
    }

    pub fn list_central_storages(&self) -> Result<Vec<CentralStorage>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                cs.id, cs.code, cs.name, cs.location_area, cs.created_at,
                (SELECT COUNT(*) FROM tools t
                 WHERE UPPER(t.central_location) = UPPER(cs.code)
                    OR UPPER(t.central_location) LIKE UPPER(cs.code) || '-%') AS tool_count
             FROM central_storages cs
             ORDER BY cs.code ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CentralStorage {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    location_area: r.get(3)?,
                    created_at: r.get(4)?,
                    tool_count: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn save_central_storage(
        &self,
        id: Option<i64>,
        code: &str,
        name: &str,
        location_area: &str,
    ) -> Result<i64> {
        let norm_code = code.trim().to_ascii_uppercase();
        if norm_code.is_empty() {
            bail!("Central storage code is required.");
        }
        let final_name = if name.trim().is_empty() {
            format!("Central Storage {}", norm_code)
        } else {
            name.trim().to_string()
        };
        let now = now_timestamp();
        let tx = self.conn.unchecked_transaction()?;

        let saved_id = if let Some(existing_id) = id {
            let old_code: String = tx
                .query_row(
                    "SELECT code FROM central_storages WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .with_context(|| "Central storage not found")?;

            tx.execute(
                "UPDATE central_storages
                 SET code = ?1, name = ?2, location_area = ?3
                 WHERE id = ?4",
                params![norm_code, final_name, location_area.trim(), existing_id],
            )
            .with_context(|| format!("Central storage code '{}' already exists", norm_code))?;

            if !old_code.eq_ignore_ascii_case(&norm_code) {
                let old_prefix = format!("{}-", old_code.to_ascii_uppercase());
                let new_prefix = format!("{}-", norm_code);
                let to_update: Vec<(i64, String)> = {
                    let mut s = tx.prepare(
                        "SELECT id, central_location FROM tools WHERE UPPER(central_location) LIKE ?1",
                    )?;
                    let pattern = format!("{}%", old_prefix);
                    let rows = s
                        .query_map(params![pattern], |r| {
                            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                        })?
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    rows
                };
                for (tid, cur_loc) in to_update {
                    if cur_loc.len() >= old_prefix.len() {
                        let suffix = &cur_loc[old_prefix.len()..];
                        let updated = format!("{}{}", new_prefix, suffix);
                        tx.execute(
                            "UPDATE tools SET central_location = ?1, updated_at = ?2 WHERE id = ?3",
                            params![updated, now, tid],
                        )?;
                    }
                }
            }
            existing_id
        } else {
            tx.execute(
                "INSERT INTO central_storages (code, name, location_area, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![norm_code, final_name, location_area.trim(), now],
            )
            .with_context(|| format!("Central storage code '{}' already exists", norm_code))?;
            tx.last_insert_rowid()
        };

        tx.commit()?;
        Ok(saved_id)
    }

    pub fn ensure_central_storage_exists(&self, code: &str) -> Result<()> {
        let norm_code = code.trim().to_ascii_uppercase();
        if norm_code.is_empty() {
            return Ok(());
        }
        let default_name = format!("Central Storage {}", norm_code);
        let now = now_timestamp();
        self.conn.execute(
            "INSERT OR IGNORE INTO central_storages (code, name, location_area, created_at)
             VALUES (?1, ?2, '', ?3)",
            params![norm_code, default_name, now],
        )?;
        Ok(())
    }

    pub fn delete_central_storage(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM central_storages WHERE id = ?1", params![id])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // App Settings Persistence
    // -------------------------------------------------------------------------

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_settings (key, value)
             VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Label Printer Quick Reasons
    // -------------------------------------------------------------------------

    fn ensure_default_quick_reasons(&self) -> Result<()> {
        if self.get_setting("quick_reasons_v1_seeded")?.is_none() {
            self.restore_default_quick_reasons()?;
            self.set_setting("quick_reasons_v1_seeded", "1")?;
        }
        Ok(())
    }

    pub fn list_quick_reasons(&self) -> Result<Vec<(i64, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, reason FROM label_quick_reasons ORDER BY sort_order ASC, id ASC")?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn add_quick_reason(&self, reason: &str) -> Result<i64> {
        let clean = reason.trim();
        if clean.is_empty() {
            bail!("Quick reason text cannot be empty.");
        }
        let next_order: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM label_quick_reasons",
            [],
            |r| r.get(0),
        )?;
        self.conn
            .execute(
                "INSERT INTO label_quick_reasons (reason, sort_order) VALUES (?1, ?2)",
                params![clean, next_order],
            )
            .with_context(|| format!("Quick reason '{}' already exists", clean))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn delete_quick_reason(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM label_quick_reasons WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn restore_default_quick_reasons(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO label_quick_reasons (reason, sort_order) VALUES (?1, ?2)",
            )?;
            for (idx, &reason) in crate::label_printer::DEFAULT_QUICK_REASONS
                .iter()
                .enumerate()
            {
                ins.execute(params![reason, idx as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Tools Catalog CRUD & Filtering
    // -------------------------------------------------------------------------

    pub fn list_tools(&self, filter: &ToolFilter) -> Result<Vec<Tool>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                t.id, t.code, t.name, t.category, t.description, t.image_path,
                t.unit_cost_cents, t.central_qty, t.central_location, t.min_central_qty,
                COALESCE(SUM(wbs.quantity), 0) AS workbench_qty,
                t.created_at, t.updated_at,
                t.work_standards_text, t.models_text
             FROM tools t
             LEFT JOIN workbench_stock wbs ON wbs.tool_id = t.id
             GROUP BY t.id
             ORDER BY t.code ASC",
        )?;

        let mut tools = stmt
            .query_map([], |row| {
                let category_str: String = row.get(3)?;
                let ws_raw: String = row.get(13)?;
                let models_raw: String = row.get(14)?;
                Ok(Tool {
                    id: row.get(0)?,
                    code: row.get(1)?,
                    name: row.get(2)?,
                    category: ToolCategory::from_str(&category_str),
                    description: row.get(4)?,
                    image_path: row.get(5)?,
                    image_paths: Vec::new(),
                    unit_cost_cents: row.get(6)?,
                    central_qty: row.get(7)?,
                    central_location: row.get(8)?,
                    min_central_qty: row.get(9)?,
                    workbench_qty: row.get(10)?,
                    work_standards: parse_comma_list(&ws_raw),
                    models: parse_comma_list(&models_raw),
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        // Attach ordered tool images
        let mut img_stmt = self.conn.prepare(
            "SELECT tool_id, image_path
             FROM tool_images
             ORDER BY sort_order ASC, id ASC",
        )?;
        let img_rows = img_stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut img_map: HashMap<i64, Vec<String>> = HashMap::new();
        for (tool_id, path) in img_rows {
            img_map.entry(tool_id).or_default().push(path);
        }
        for tool in &mut tools {
            if let Some(paths) = img_map.remove(&tool.id) {
                tool.image_paths = paths;
            } else if let Some(ref single) = tool.image_path {
                if !single.trim().is_empty() {
                    tool.image_paths = vec![single.clone()];
                }
            }
            tool.image_path = tool.image_paths.first().cloned();
        }

        let search_lower = filter.search.trim().to_lowercase();

        tools.retain(|t| {
            if let Some(tid) = filter.tool_id {
                if t.id != tid {
                    return false;
                }
            }
            if let Some(ref cat) = filter.category {
                if t.category.as_str() != cat {
                    return false;
                }
            }
            if filter.low_stock_only && t.alert_level().is_none() {
                return false;
            }
            if let Some(ref model_code) = filter.model {
                if !contains_token_ci(&t.models, model_code) {
                    return false;
                }
            }
            match &filter.work_standard {
                WorkStandardFilter::All => {}
                WorkStandardFilter::Unassigned => {
                    if !t.work_standards.is_empty() {
                        return false;
                    }
                }
                WorkStandardFilter::Specific(ws_code) => {
                    if !contains_token_ci(&t.work_standards, ws_code) {
                        return false;
                    }
                }
            }
            if !search_lower.is_empty() {
                let matches_text = t.code.to_lowercase().contains(&search_lower)
                    || t.name.to_lowercase().contains(&search_lower)
                    || t.description.to_lowercase().contains(&search_lower)
                    || t.central_location.to_lowercase().contains(&search_lower)
                    || t.models
                        .iter()
                        .any(|m| m.to_lowercase().contains(&search_lower))
                    || t.work_standards
                        .iter()
                        .any(|ws| ws.to_lowercase().contains(&search_lower));
                if !matches_text {
                    return false;
                }
            }
            true
        });

        Ok(tools)
    }

    #[cfg(test)]
    pub fn get_tool(&self, tool_id: i64) -> Result<Option<Tool>> {
        let all = self.list_tools(&ToolFilter::default())?;
        Ok(all.into_iter().find(|t| t.id == tool_id))
    }

    // -------------------------------------------------------------------------
    // Monotonic EXJIGxxx Reference Generator
    // -------------------------------------------------------------------------

    fn next_exjig_seq_on_conn(conn: &Connection) -> Result<u32> {
        let mut max_seq: u32 = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'exjig_last_seq'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);

        {
            let mut stmt = conn.prepare("SELECT code FROM tools WHERE UPPER(code) LIKE 'EXJIG%'")?;
            let codes = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for c in codes.flatten() {
                if let Some(n) = parse_exjig_number(&c) {
                    max_seq = max_seq.max(n);
                }
            }
        }

        {
            let mut stmt = conn.prepare(
                "SELECT new_tool_code FROM tool_requests
                 WHERE new_tool_code IS NOT NULL AND UPPER(new_tool_code) LIKE 'EXJIG%'",
            )?;
            let codes = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for c in codes.flatten() {
                if let Some(n) = parse_exjig_number(&c) {
                    max_seq = max_seq.max(n);
                }
            }
        }

        Ok(max_seq.saturating_add(1).max(1))
    }

    fn record_exjig_seq_on_conn(conn: &Connection, code: &str) -> Result<()> {
        let Some(seq) = parse_exjig_number(code) else {
            return Ok(());
        };
        let cur: u32 = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'exjig_last_seq'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        if seq > cur {
            conn.execute(
                "INSERT INTO app_settings (key, value)
                 VALUES ('exjig_last_seq', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![seq.to_string()],
            )?;
        }
        Ok(())
    }

    pub fn peek_next_exjig_seq(&self) -> Result<u32> {
        Self::next_exjig_seq_on_conn(&self.conn)
    }

    pub fn peek_next_exjig_code(&self) -> Result<String> {
        Ok(format_exjig_code(self.peek_next_exjig_seq()?))
    }

    pub fn save_tool(&self, input: &ToolInput) -> Result<i64> {
        let name = input.name.trim();
        if name.is_empty() {
            bail!("Tool name is required.");
        }
        if input.id.is_some() && input.code.trim().is_empty() {
            bail!("Tool code is required when editing an existing tool.");
        }
        if input.unit_cost_cents < 0 {
            bail!("Unit cost cannot be negative.");
        }
        if input.central_qty < 0 || input.min_central_qty < 0 {
            bail!("Quantities cannot be negative.");
        }

        let tx = self.conn.unchecked_transaction()?;
        let code_owned = if input.code.trim().is_empty() {
            format_exjig_code(Self::next_exjig_seq_on_conn(&tx)?)
        } else {
            input.code.trim().to_string()
        };
        let code = code_owned.as_str();
        let now = now_timestamp();
        let effective_images: Vec<String> = if !input.image_paths.is_empty() {
            input.image_paths.clone()
        } else if let Some(ref single) = input.image_path {
            if !single.trim().is_empty() {
                vec![single.clone()]
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let primary_img: Option<String> = effective_images.first().cloned();

        let ws_text = format_comma_list(&parse_comma_list(&format_comma_list(
            &input.work_standards,
        )));
        let models_text = format_comma_list(&parse_comma_list(&format_comma_list(&input.models)));

        let tool_id = if let Some(existing_id) = input.id {
            let old_central_qty: i64 = tx
                .query_row(
                    "SELECT central_qty FROM tools WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .with_context(|| "Tool not found")?;

            tx.execute(
                "UPDATE tools
                 SET code = ?1, name = ?2, category = ?3, description = ?4,
                     work_standards_text = ?5, models_text = ?6,
                     image_path = ?7, unit_cost_cents = ?8, central_qty = ?9,
                     central_location = ?10, min_central_qty = ?11, updated_at = ?12
                 WHERE id = ?13",
                params![
                    code,
                    name,
                    input.category.as_str(),
                    input.description.trim(),
                    ws_text,
                    models_text,
                    primary_img,
                    input.unit_cost_cents,
                    input.central_qty,
                    input.central_location.trim(),
                    input.min_central_qty,
                    now,
                    existing_id
                ],
            )
            .with_context(|| format!("Failed to update tool '{}'", code))?;

            let delta = input.central_qty - old_central_qty;
            if delta != 0 {
                tx.execute(
                    "INSERT INTO stock_movements
                        (tool_id, movement_type, quantity, notes, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        existing_id,
                        MovementType::CentralAdjustment.as_db_str(),
                        delta,
                        format!(
                            "Adjusted via Catalog Edit ({} -> {})",
                            old_central_qty, input.central_qty
                        ),
                        now
                    ],
                )?;
            }
            existing_id
        } else {
            tx.execute(
                "INSERT INTO tools
                    (code, name, category, description,
                     work_standards_text, models_text,
                     image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                     created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    code,
                    name,
                    input.category.as_str(),
                    input.description.trim(),
                    ws_text,
                    models_text,
                    primary_img,
                    input.unit_cost_cents,
                    input.central_qty,
                    input.central_location.trim(),
                    input.min_central_qty,
                    now,
                    now
                ],
            )
            .with_context(|| format!("Tool code '{}' already exists or is invalid", code))?;
            let new_id = tx.last_insert_rowid();

            if input.central_qty > 0 {
                tx.execute(
                    "INSERT INTO stock_movements
                        (tool_id, movement_type, quantity, notes, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        new_id,
                        MovementType::CentralRestock.as_db_str(),
                        input.central_qty,
                        "Initial Central Storage stock",
                        now
                    ],
                )?;
            }
            new_id
        };

        tx.execute(
            "DELETE FROM tool_images WHERE tool_id = ?1",
            params![tool_id],
        )?;
        {
            let mut ins_img = tx.prepare(
                "INSERT INTO tool_images (tool_id, image_path, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (idx, img_path) in effective_images.iter().enumerate() {
                ins_img.execute(params![tool_id, img_path, idx as i64, now])?;
            }
        }

        Self::record_exjig_seq_on_conn(&tx, code)?;
        tx.commit()?;
        Ok(tool_id)
    }

    /// Atomically imports parsed Excel/CSV tool rows, upserting Tools (preserving existing stock,
    /// bin, unit cost, and images) and merging comma-separated Models & Work Standards tokens.
    pub fn import_tool_rows(&self, rows: &[ImportedToolRow]) -> Result<ImportSummary> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_timestamp();
        let mut summary = ImportSummary::default();

        let mut tool_by_code: HashMap<String, (i64, String, String)> = {
            let mut s = tx.prepare("SELECT id, code, work_standards_text, models_text FROM tools")?;
            let rows_vec = s
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows_vec
                .into_iter()
                .map(|(id, c, ws, models)| (c.trim().to_ascii_uppercase(), (id, ws, models)))
                .collect()
        };

        for row in rows {
            let code_owned = if row.code.trim().is_empty() {
                format_exjig_code(Self::next_exjig_seq_on_conn(&tx)?)
            } else {
                row.code.trim().to_string()
            };
            let code = code_owned.as_str();
            let code_key = code.to_ascii_uppercase();
            let name = if row.name.trim().is_empty() {
                code
            } else {
                row.name.trim()
            };

            if let Some((existing_id, existing_ws_raw, existing_models_raw)) =
                tool_by_code.get(&code_key).cloned()
            {
                let merged_ws = format_comma_list(&merge_comma_lists(
                    &parse_comma_list(&existing_ws_raw),
                    &row.work_standards,
                ));
                let merged_models = format_comma_list(&merge_comma_lists(
                    &parse_comma_list(&existing_models_raw),
                    &row.models,
                ));

                tx.execute(
                    "UPDATE tools
                     SET name = ?1,
                         description = CASE WHEN ?2 != '' THEN ?2 ELSE description END,
                         work_standards_text = ?3,
                         models_text = ?4,
                         updated_at = ?5
                     WHERE id = ?6",
                    params![
                        name,
                        row.description.trim(),
                        merged_ws,
                        merged_models,
                        now,
                        existing_id
                    ],
                )?;
                tool_by_code.insert(code_key, (existing_id, merged_ws, merged_models));
                summary.tools_updated += 1;
            } else {
                let central_qty = row.central_qty.unwrap_or(0).max(0);
                let min_central_qty = row.min_central_qty.unwrap_or(1).max(0);
                let unit_cost_cents = row.unit_cost_cents.unwrap_or(0).max(0);
                let central_location = row.central_location.as_deref().unwrap_or("").trim();
                let ws_text = format_comma_list(&parse_comma_list(&format_comma_list(
                    &row.work_standards,
                )));
                let models_text =
                    format_comma_list(&parse_comma_list(&format_comma_list(&row.models)));

                tx.execute(
                    "INSERT INTO tools
                        (code, name, category, description,
                         work_standards_text, models_text,
                         image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                         created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        code,
                        name,
                        row.category.as_str(),
                        row.description.trim(),
                        ws_text,
                        models_text,
                        unit_cost_cents,
                        central_qty,
                        central_location,
                        min_central_qty,
                        now,
                        now
                    ],
                )?;
                let new_id = tx.last_insert_rowid();
                if central_qty > 0 {
                    tx.execute(
                        "INSERT INTO stock_movements
                            (tool_id, movement_type, quantity, notes, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            new_id,
                            MovementType::CentralRestock.as_db_str(),
                            central_qty,
                            "Initial stock via Excel import",
                            now
                        ],
                    )?;
                }
                tool_by_code.insert(code_key, (new_id, ws_text, models_text));
                summary.tools_created += 1;
            }
            Self::record_exjig_seq_on_conn(&tx, code)?;
        }

        tx.commit()?;
        Ok(summary)
    }

    pub fn get_tool_images(&self, tool_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT image_path FROM tool_images WHERE tool_id = ?1 ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt
            .query_map(params![tool_id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn set_tool_images(&self, tool_id: i64, image_paths: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_timestamp();
        let primary = image_paths.first().cloned();
        tx.execute(
            "UPDATE tools SET image_path = ?1, updated_at = ?2 WHERE id = ?3",
            params![primary, now, tool_id],
        )?;
        tx.execute(
            "DELETE FROM tool_images WHERE tool_id = ?1",
            params![tool_id],
        )?;
        {
            let mut ins = tx.prepare(
                "INSERT INTO tool_images (tool_id, image_path, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (idx, p) in image_paths.iter().enumerate() {
                ins.execute(params![tool_id, p, idx as i64, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_tool(&self, tool_id: i64) -> Result<()> {
        let wb_qty: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(quantity), 0) FROM workbench_stock WHERE tool_id = ?1",
            params![tool_id],
            |r| r.get(0),
        )?;
        if wb_qty > 0 {
            bail!(
                "Cannot delete tool while {} unit(s) are still stationed at workbenches. Return them to Central Storage first.",
                wb_qty
            );
        }
        self.conn
            .execute("DELETE FROM tools WHERE id = ?1", params![tool_id])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Workbenches & Storage Movements
    // -------------------------------------------------------------------------

    pub fn list_workbenches(&self) -> Result<Vec<Workbench>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                wb.id, wb.code, wb.name, wb.location_area,
                COALESCE(SUM(wbs.quantity), 0) AS total_units,
                COALESCE(SUM(wbs.quantity * t.unit_cost_cents), 0) AS total_value_cents,
                wb.created_at
             FROM workbenches wb
             LEFT JOIN workbench_stock wbs ON wbs.workbench_id = wb.id
             LEFT JOIN tools t ON t.id = wbs.tool_id
             GROUP BY wb.id
             ORDER BY wb.code ASC",
        )?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Workbench {
                    id: row.get(0)?,
                    code: row.get(1)?,
                    name: row.get(2)?,
                    location_area: row.get(3)?,
                    total_units: row.get(4)?,
                    total_value_cents: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn save_workbench(
        &self,
        id: Option<i64>,
        code: &str,
        name: &str,
        location_area: &str,
    ) -> Result<i64> {
        let code = code.trim();
        let name = name.trim();
        if code.is_empty() || name.is_empty() {
            bail!("Workbench code and name are required.");
        }

        if let Some(existing_id) = id {
            self.conn
                .execute(
                    "UPDATE workbenches
                     SET code = ?1, name = ?2, location_area = ?3
                     WHERE id = ?4",
                    params![code, name, location_area.trim(), existing_id],
                )
                .with_context(|| format!("Failed to update workbench '{}'", code))?;
            Ok(existing_id)
        } else {
            let now = now_timestamp();
            self.conn
                .execute(
                    "INSERT INTO workbenches (code, name, location_area, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![code, name, location_area.trim(), now],
                )
                .with_context(|| format!("Workbench code '{}' already exists or is invalid", code))?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    pub fn delete_workbench(&self, workbench_id: i64) -> Result<()> {
        let total_units: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(quantity), 0) FROM workbench_stock WHERE workbench_id = ?1",
            params![workbench_id],
            |r| r.get(0),
        )?;
        if total_units > 0 {
            bail!(
                "Cannot delete workbench while it holds {} tool unit(s). Return them to Central Storage first.",
                total_units
            );
        }
        self.conn.execute(
            "DELETE FROM workbenches WHERE id = ?1",
            params![workbench_id],
        )?;
        Ok(())
    }

    pub fn list_workbench_stock(
        &self,
        workbench_id: Option<i64>,
    ) -> Result<Vec<WorkbenchStockItem>> {
        let sql = if workbench_id.is_some() {
            "SELECT
                wb.id, wb.code, wb.name,
                t.id, t.code, t.name, t.category, t.image_path, t.unit_cost_cents,
                wbs.quantity, wbs.position
             FROM workbench_stock wbs
             INNER JOIN workbenches wb ON wb.id = wbs.workbench_id
             INNER JOIN tools t ON t.id = wbs.tool_id
             WHERE wbs.quantity > 0 AND wb.id = ?1
             ORDER BY wb.code ASC, t.code ASC"
        } else {
            "SELECT
                wb.id, wb.code, wb.name,
                t.id, t.code, t.name, t.category, t.image_path, t.unit_cost_cents,
                wbs.quantity, wbs.position
             FROM workbench_stock wbs
             INNER JOIN workbenches wb ON wb.id = wbs.workbench_id
             INNER JOIN tools t ON t.id = wbs.tool_id
             WHERE wbs.quantity > 0
             ORDER BY wb.code ASC, t.code ASC"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let mapper = |row: &rusqlite::Row<'_>| {
            let cat_str: String = row.get(6)?;
            Ok(WorkbenchStockItem {
                workbench_id: row.get(0)?,
                workbench_code: row.get(1)?,
                workbench_name: row.get(2)?,
                tool_id: row.get(3)?,
                tool_code: row.get(4)?,
                tool_name: row.get(5)?,
                tool_category: ToolCategory::from_str(&cat_str),
                image_path: row.get(7)?,
                unit_cost_cents: row.get(8)?,
                quantity: row.get(9)?,
                position: row.get(10)?,
            })
        };

        let items = if let Some(wb_id) = workbench_id {
            stmt.query_map(params![wb_id], mapper)?
                .collect::<std::result::Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], mapper)?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        Ok(items)
    }

    pub fn update_workbench_item_position(
        &self,
        workbench_id: i64,
        tool_id: i64,
        position: &str,
    ) -> Result<()> {
        let updated = self.conn.execute(
            "UPDATE workbench_stock SET position = ?1 WHERE workbench_id = ?2 AND tool_id = ?3",
            params![position.trim(), workbench_id, tool_id],
        )?;
        if updated == 0 {
            bail!("Tool is not currently stationed at that workbench.");
        }
        Ok(())
    }

    pub fn move_central_to_workbench(
        &self,
        tool_id: i64,
        workbench_id: i64,
        qty: i64,
        reference_request_id: Option<i64>,
        dest_position: &str,
        notes: &str,
    ) -> Result<()> {
        if qty <= 0 {
            bail!("Transfer quantity must be greater than zero.");
        }
        let tx = self.conn.unchecked_transaction()?;
        Self::tx_move_central_to_workbench(
            &tx,
            tool_id,
            workbench_id,
            qty,
            reference_request_id,
            dest_position,
            notes,
        )?;
        tx.commit()?;
        Ok(())
    }

    fn tx_move_central_to_workbench(
        tx: &rusqlite::Transaction<'_>,
        tool_id: i64,
        workbench_id: i64,
        qty: i64,
        reference_request_id: Option<i64>,
        dest_position: &str,
        notes: &str,
    ) -> Result<()> {
        let (tool_code, central_qty): (String, i64) = tx
            .query_row(
                "SELECT code, central_qty FROM tools WHERE id = ?1",
                params![tool_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .with_context(|| "Selected tool does not exist")?;

        if central_qty < qty {
            bail!(
                "Insufficient stock in Central Storage for '{}': available {}, requested {}.",
                tool_code,
                central_qty,
                qty
            );
        }

        let now = now_timestamp();
        tx.execute(
            "UPDATE tools SET central_qty = central_qty - ?1, updated_at = ?2 WHERE id = ?3",
            params![qty, now, tool_id],
        )?;

        tx.execute(
            "INSERT INTO workbench_stock (workbench_id, tool_id, quantity, position)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(workbench_id, tool_id) DO UPDATE SET
                quantity = quantity + excluded.quantity,
                position = CASE WHEN excluded.position != '' THEN excluded.position ELSE workbench_stock.position END",
            params![workbench_id, tool_id, qty, dest_position.trim()],
        )?;

        tx.execute(
            "INSERT INTO stock_movements
                (tool_id, movement_type, from_workbench_id, to_workbench_id, quantity, reference_request_id, notes, created_at)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7)",
            params![
                tool_id,
                MovementType::CentralToWorkbench.as_db_str(),
                workbench_id,
                qty,
                reference_request_id,
                notes.trim(),
                now
            ],
        )?;
        Ok(())
    }

    pub fn move_workbench_to_central(
        &self,
        tool_id: i64,
        workbench_id: i64,
        qty: i64,
        notes: &str,
    ) -> Result<()> {
        if qty <= 0 {
            bail!("Return quantity must be greater than zero.");
        }
        let tx = self.conn.unchecked_transaction()?;
        let available: i64 = tx
            .query_row(
                "SELECT quantity FROM workbench_stock WHERE workbench_id = ?1 AND tool_id = ?2",
                params![workbench_id, tool_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);

        if available < qty {
            bail!(
                "Insufficient stock at selected workbench: available {}, trying to return {}.",
                available,
                qty
            );
        }

        let now = now_timestamp();
        if available == qty {
            tx.execute(
                "DELETE FROM workbench_stock WHERE workbench_id = ?1 AND tool_id = ?2",
                params![workbench_id, tool_id],
            )?;
        } else {
            tx.execute(
                "UPDATE workbench_stock SET quantity = quantity - ?1 WHERE workbench_id = ?2 AND tool_id = ?3",
                params![qty, workbench_id, tool_id],
            )?;
        }

        tx.execute(
            "UPDATE tools SET central_qty = central_qty + ?1, updated_at = ?2 WHERE id = ?3",
            params![qty, now, tool_id],
        )?;

        tx.execute(
            "INSERT INTO stock_movements
                (tool_id, movement_type, from_workbench_id, to_workbench_id, quantity, notes, created_at)
             VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6)",
            params![
                tool_id,
                MovementType::WorkbenchToCentral.as_db_str(),
                workbench_id,
                qty,
                notes.trim(),
                now
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn move_workbench_to_workbench(
        &self,
        tool_id: i64,
        from_wb_id: i64,
        to_wb_id: i64,
        qty: i64,
        dest_position: &str,
        notes: &str,
    ) -> Result<()> {
        if qty <= 0 {
            bail!("Transfer quantity must be greater than zero.");
        }
        if from_wb_id == to_wb_id {
            bail!("Source and destination workbenches must be different.");
        }
        let tx = self.conn.unchecked_transaction()?;
        let available: i64 = tx
            .query_row(
                "SELECT quantity FROM workbench_stock WHERE workbench_id = ?1 AND tool_id = ?2",
                params![from_wb_id, tool_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);

        if available < qty {
            bail!(
                "Insufficient stock at source workbench: available {}, requested {}.",
                available,
                qty
            );
        }

        let now = now_timestamp();
        if available == qty {
            tx.execute(
                "DELETE FROM workbench_stock WHERE workbench_id = ?1 AND tool_id = ?2",
                params![from_wb_id, tool_id],
            )?;
        } else {
            tx.execute(
                "UPDATE workbench_stock SET quantity = quantity - ?1 WHERE workbench_id = ?2 AND tool_id = ?3",
                params![qty, from_wb_id, tool_id],
            )?;
        }

        tx.execute(
            "INSERT INTO workbench_stock (workbench_id, tool_id, quantity, position)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(workbench_id, tool_id) DO UPDATE SET
                quantity = quantity + excluded.quantity,
                position = CASE WHEN excluded.position != '' THEN excluded.position ELSE workbench_stock.position END",
            params![to_wb_id, tool_id, qty, dest_position.trim()],
        )?;

        tx.execute(
            "INSERT INTO stock_movements
                (tool_id, movement_type, from_workbench_id, to_workbench_id, quantity, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                tool_id,
                MovementType::WorkbenchToWorkbench.as_db_str(),
                from_wb_id,
                to_wb_id,
                qty,
                notes.trim(),
                now
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn restock_central(
        &self,
        tool_id: i64,
        qty: i64,
        new_unit_cost_cents: Option<i64>,
        reference_request_id: Option<i64>,
        notes: &str,
    ) -> Result<()> {
        if qty <= 0 {
            bail!("Restock quantity must be greater than zero.");
        }
        let tx = self.conn.unchecked_transaction()?;
        Self::tx_restock_central(&tx, tool_id, qty, new_unit_cost_cents, reference_request_id, notes)?;
        tx.commit()?;
        Ok(())
    }

    fn tx_restock_central(
        tx: &rusqlite::Transaction<'_>,
        tool_id: i64,
        qty: i64,
        new_unit_cost_cents: Option<i64>,
        reference_request_id: Option<i64>,
        notes: &str,
    ) -> Result<()> {
        let now = now_timestamp();
        if let Some(cost) = new_unit_cost_cents {
            if cost < 0 {
                bail!("Unit cost cannot be negative.");
            }
            tx.execute(
                "UPDATE tools SET central_qty = central_qty + ?1, unit_cost_cents = ?2, updated_at = ?3 WHERE id = ?4",
                params![qty, cost, now, tool_id],
            )?;
        } else {
            tx.execute(
                "UPDATE tools SET central_qty = central_qty + ?1, updated_at = ?2 WHERE id = ?3",
                params![qty, now, tool_id],
            )?;
        }

        tx.execute(
            "INSERT INTO stock_movements
                (tool_id, movement_type, quantity, reference_request_id, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                tool_id,
                MovementType::CentralRestock.as_db_str(),
                qty,
                reference_request_id,
                notes.trim(),
                now
            ],
        )?;
        Ok(())
    }

    pub fn adjust_central_stock(&self, tool_id: i64, new_central_qty: i64, notes: &str) -> Result<()> {
        if new_central_qty < 0 {
            bail!("Central quantity cannot be negative.");
        }
        let tx = self.conn.unchecked_transaction()?;
        let old_qty: i64 = tx
            .query_row(
                "SELECT central_qty FROM tools WHERE id = ?1",
                params![tool_id],
                |r| r.get(0),
            )
            .with_context(|| "Tool not found")?;

        let delta = new_central_qty - old_qty;
        if delta == 0 {
            return Ok(());
        }
        let now = now_timestamp();
        tx.execute(
            "UPDATE tools SET central_qty = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_central_qty, now, tool_id],
        )?;
        let final_notes = if notes.trim().is_empty() {
            format!("Cycle count adjustment ({} -> {})", old_qty, new_central_qty)
        } else {
            format!("{} ({} -> {})", notes.trim(), old_qty, new_central_qty)
        };
        tx.execute(
            "INSERT INTO stock_movements (tool_id, movement_type, quantity, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                tool_id,
                MovementType::CentralAdjustment.as_db_str(),
                delta,
                final_notes,
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_stock_movements(
        &self,
        tool_id: Option<i64>,
        workbench_id: Option<i64>,
        movement_type: Option<MovementType>,
        limit: usize,
    ) -> Result<Vec<StockMovement>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                sm.id, sm.tool_id, t.code, t.name, sm.movement_type,
                sm.from_workbench_id, fwb.code,
                sm.to_workbench_id, twb.code,
                sm.quantity, sm.reference_request_id, sm.notes, sm.created_at
             FROM stock_movements sm
             INNER JOIN tools t ON t.id = sm.tool_id
             LEFT JOIN workbenches fwb ON fwb.id = sm.from_workbench_id
             LEFT JOIN workbenches twb ON twb.id = sm.to_workbench_id
             ORDER BY sm.id DESC
             LIMIT ?1",
        )?;

        let mut rows = stmt
            .query_map(params![limit.max(1) as i64], |row| {
                let mt_str: String = row.get(4)?;
                Ok(StockMovement {
                    id: row.get(0)?,
                    tool_id: row.get(1)?,
                    tool_code: row.get(2)?,
                    tool_name: row.get(3)?,
                    movement_type: MovementType::from_db_str(&mt_str),
                    from_workbench_id: row.get(5)?,
                    from_workbench_code: row.get(6)?,
                    to_workbench_id: row.get(7)?,
                    to_workbench_code: row.get(8)?,
                    quantity: row.get(9)?,
                    reference_request_id: row.get(10)?,
                    notes: row.get(11)?,
                    created_at: row.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        rows.retain(|m| {
            if let Some(tid) = tool_id {
                if m.tool_id != tid {
                    return false;
                }
            }
            if let Some(wbid) = workbench_id {
                if m.from_workbench_id != Some(wbid) && m.to_workbench_id != Some(wbid) {
                    return false;
                }
            }
            if let Some(mt) = movement_type {
                if m.movement_type != mt {
                    return false;
                }
            }
            true
        });

        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Alerts & Dashboard
    // -------------------------------------------------------------------------

    pub fn list_low_stock_tools(&self) -> Result<Vec<Tool>> {
        let mut tools = self.list_tools(&ToolFilter {
            low_stock_only: true,
            ..Default::default()
        })?;
        tools.sort_by(|a, b| {
            a.central_qty
                .cmp(&b.central_qty)
                .then_with(|| a.code.cmp(&b.code))
        });
        Ok(tools)
    }

    pub fn get_dashboard_stats(&self) -> Result<DashboardStats> {
        let (total_tools, central_units, central_value, low_stock_count, out_of_stock_count): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = self.conn.query_row(
            "SELECT
                COUNT(*),
                COALESCE(SUM(central_qty), 0),
                COALESCE(SUM(central_qty * unit_cost_cents), 0),
                COALESCE(SUM(CASE WHEN central_qty > 0 AND central_qty <= min_central_qty THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN central_qty <= 0 THEN 1 ELSE 0 END), 0)
             FROM tools",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;

        let (workbench_units, workbench_value): (i64, i64) = self.conn.query_row(
            "SELECT
                COALESCE(SUM(wbs.quantity), 0),
                COALESCE(SUM(wbs.quantity * t.unit_cost_cents), 0)
             FROM workbench_stock wbs
             INNER JOIN tools t ON t.id = wbs.tool_id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let pending_requests_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tool_requests WHERE status IN ('Pending', 'Ordered')",
            [],
            |r| r.get(0),
        )?;

        Ok(DashboardStats {
            total_tools,
            central_units,
            workbench_units,
            total_value_cents: central_value + workbench_value,
            low_stock_count,
            out_of_stock_count,
            pending_requests_count,
        })
    }

    // -------------------------------------------------------------------------
    // Tool Requests Workflow
    // -------------------------------------------------------------------------

    pub fn create_internal_request(
        &self,
        tool_id: i64,
        workbench_id: i64,
        quantity: i64,
        priority: RequestPriority,
        note: &str,
    ) -> Result<i64> {
        if quantity <= 0 {
            bail!("Requested quantity must be greater than zero.");
        }
        let unit_cost_cents: i64 = self
            .conn
            .query_row(
                "SELECT unit_cost_cents FROM tools WHERE id = ?1",
                params![tool_id],
                |r| r.get(0),
            )
            .with_context(|| "Selected tool not found")?;

        let now = now_timestamp();
        self.conn.execute(
            "INSERT INTO tool_requests
                (request_kind, tool_id, workbench_id, quantity,
                 estimated_unit_cost_cents, priority, status, requester_note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'Pending', ?7, ?8)",
            params![
                RequestKind::InternalTransfer.as_db_str(),
                tool_id,
                workbench_id,
                quantity,
                unit_cost_cents,
                priority.as_str(),
                note.trim(),
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn create_purchase_request(
        &self,
        tool_id: Option<i64>,
        new_tool_code: Option<&str>,
        new_tool_name: Option<&str>,
        workbench_id: Option<i64>,
        quantity: i64,
        estimated_unit_cost_cents: i64,
        priority: RequestPriority,
        note: &str,
    ) -> Result<i64> {
        if quantity <= 0 {
            bail!("Requested quantity must be greater than zero.");
        }
        if estimated_unit_cost_cents < 0 {
            bail!("Estimated unit cost cannot be negative.");
        }
        let clean_new_code = new_tool_code.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let clean_new_name = new_tool_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

        if tool_id.is_none() && clean_new_name.is_none() {
            bail!("Select an existing tool or enter a name for the new tool.");
        }

        let now = now_timestamp();
        self.conn.execute(
            "INSERT INTO tool_requests
                (request_kind, tool_id, new_tool_code, new_tool_name, workbench_id,
                 quantity, estimated_unit_cost_cents, priority, status, requester_note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'Pending', ?9, ?10)",
            params![
                RequestKind::PurchaseRestock.as_db_str(),
                tool_id,
                clean_new_code,
                clean_new_name,
                workbench_id,
                quantity,
                estimated_unit_cost_cents,
                priority.as_str(),
                note.trim(),
                now
            ],
        )?;
        let req_id = self.conn.last_insert_rowid();
        if let Some(ref c) = clean_new_code {
            Self::record_exjig_seq_on_conn(&self.conn, c)?;
        }
        Ok(req_id)
    }

    pub fn fulfill_internal_request(&self, request_id: i64, notes: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;

        let (kind_str, status_str, tool_id, workbench_id, qty): (
            String,
            String,
            Option<i64>,
            Option<i64>,
            i64,
        ) = tx
            .query_row(
                "SELECT request_kind, status, tool_id, workbench_id, quantity
                 FROM tool_requests WHERE id = ?1",
                params![request_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .with_context(|| "Request not found")?;

        if RequestKind::from_db_str(&kind_str) != RequestKind::InternalTransfer {
            bail!("Only Internal Transfer requests can be fulfilled via Central -> Workbench transfer.");
        }
        if RequestStatus::from_str(&status_str) != RequestStatus::Pending {
            bail!("Request #{} is already '{}'.", request_id, status_str);
        }

        let tool_id = tool_id.ok_or_else(|| anyhow!("Request has no linked catalog tool"))?;
        let workbench_id = workbench_id.ok_or_else(|| anyhow!("Request has no target workbench"))?;

        let final_note = if notes.trim().is_empty() {
            format!("Fulfilled request #{}", request_id)
        } else {
            notes.trim().to_string()
        };

        Self::tx_move_central_to_workbench(
            &tx,
            tool_id,
            workbench_id,
            qty,
            Some(request_id),
            "",
            &final_note,
        )?;

        let now = now_timestamp();
        tx.execute(
            "UPDATE tool_requests SET status = 'Fulfilled', resolved_at = ?1 WHERE id = ?2",
            params![now, request_id],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn mark_purchase_ordered(&self, request_id: i64) -> Result<()> {
        let updated = self.conn.execute(
            "UPDATE tool_requests
             SET status = 'Ordered'
             WHERE id = ?1 AND request_kind = 'PURCHASE_RESTOCK' AND status = 'Pending'",
            params![request_id],
        )?;
        if updated == 0 {
            bail!("Request #{} must be a Pending purchase request.", request_id);
        }
        Ok(())
    }

    pub fn receive_purchase_request_existing(
        &self,
        request_id: i64,
        received_qty: i64,
        actual_unit_cost_cents: Option<i64>,
        notes: &str,
    ) -> Result<()> {
        if received_qty <= 0 {
            bail!("Received quantity must be greater than zero.");
        }

        let tx = self.conn.unchecked_transaction()?;
        let (kind_str, status_str, tool_id): (String, String, Option<i64>) = tx
            .query_row(
                "SELECT request_kind, status, tool_id FROM tool_requests WHERE id = ?1",
                params![request_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .with_context(|| "Request not found")?;

        if RequestKind::from_db_str(&kind_str) != RequestKind::PurchaseRestock {
            bail!("Only Purchase / Restock requests can be received into Central Storage.");
        }
        let status = RequestStatus::from_str(&status_str);
        if status != RequestStatus::Pending && status != RequestStatus::Ordered {
            bail!("Request #{} is already '{}'.", request_id, status_str);
        }
        let tool_id = tool_id.ok_or_else(|| {
            anyhow!("This request is for a brand-new tool; register it in the catalog when receiving.")
        })?;

        let final_note = if notes.trim().is_empty() {
            format!("Received purchase request #{}", request_id)
        } else {
            notes.trim().to_string()
        };

        Self::tx_restock_central(
            &tx,
            tool_id,
            received_qty,
            actual_unit_cost_cents,
            Some(request_id),
            &final_note,
        )?;

        let now = now_timestamp();
        tx.execute(
            "UPDATE tool_requests SET status = 'Received', resolved_at = ?1 WHERE id = ?2",
            params![now, request_id],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn receive_purchase_request_new_tool(
        &self,
        request_id: i64,
        new_tool: &ToolInput,
        notes: &str,
    ) -> Result<i64> {
        if new_tool.central_qty <= 0 {
            bail!("Received quantity must be greater than zero.");
        }
        let name = new_tool.name.trim();
        if name.is_empty() {
            bail!("New tool name is required.");
        }

        let tx = self.conn.unchecked_transaction()?;
        let code_owned = if new_tool.code.trim().is_empty() {
            format_exjig_code(Self::next_exjig_seq_on_conn(&tx)?)
        } else {
            new_tool.code.trim().to_string()
        };
        let code = code_owned.as_str();
        let (kind_str, status_str): (String, String) = tx
            .query_row(
                "SELECT request_kind, status FROM tool_requests WHERE id = ?1",
                params![request_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .with_context(|| "Request not found")?;

        if RequestKind::from_db_str(&kind_str) != RequestKind::PurchaseRestock {
            bail!("Only Purchase / Restock requests can be received.");
        }
        let status = RequestStatus::from_str(&status_str);
        if status != RequestStatus::Pending && status != RequestStatus::Ordered {
            bail!("Request #{} is already '{}'.", request_id, status_str);
        }

        let now = now_timestamp();
        let effective_images: Vec<String> = if !new_tool.image_paths.is_empty() {
            new_tool.image_paths.clone()
        } else if let Some(ref single) = new_tool.image_path {
            if !single.trim().is_empty() {
                vec![single.clone()]
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let ws_text = format_comma_list(&parse_comma_list(&format_comma_list(
            &new_tool.work_standards,
        )));
        let models_text =
            format_comma_list(&parse_comma_list(&format_comma_list(&new_tool.models)));
        let primary_img = effective_images.first().cloned();
        tx.execute(
            "INSERT INTO tools
                (code, name, category, description,
                 work_standards_text, models_text,
                 image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                code,
                name,
                new_tool.category.as_str(),
                new_tool.description.trim(),
                ws_text,
                models_text,
                primary_img,
                new_tool.unit_cost_cents,
                new_tool.central_qty,
                new_tool.central_location.trim(),
                new_tool.min_central_qty,
                now,
                now
            ],
        )
        .with_context(|| format!("Tool code '{}' already exists or is invalid", code))?;
        let new_tool_id = tx.last_insert_rowid();

        {
            let mut ins_img = tx.prepare(
                "INSERT INTO tool_images (tool_id, image_path, sort_order, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (idx, img_path) in effective_images.iter().enumerate() {
                ins_img.execute(params![new_tool_id, img_path, idx as i64, now])?;
            }
        }

        let final_note = if notes.trim().is_empty() {
            format!("New tool received from purchase request #{}", request_id)
        } else {
            notes.trim().to_string()
        };

        tx.execute(
            "INSERT INTO stock_movements
                (tool_id, movement_type, quantity, reference_request_id, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                new_tool_id,
                MovementType::CentralRestock.as_db_str(),
                new_tool.central_qty,
                request_id,
                final_note,
                now
            ],
        )?;

        tx.execute(
            "UPDATE tool_requests
             SET tool_id = ?1, status = 'Received', resolved_at = ?2
             WHERE id = ?3",
            params![new_tool_id, now, request_id],
        )?;

        Self::record_exjig_seq_on_conn(&tx, code)?;
        tx.commit()?;
        Ok(new_tool_id)
    }

    pub fn cancel_request(&self, request_id: i64) -> Result<()> {
        let now = now_timestamp();
        let updated = self.conn.execute(
            "UPDATE tool_requests
             SET status = 'Cancelled', resolved_at = ?1
             WHERE id = ?2 AND status IN ('Pending', 'Ordered')",
            params![now, request_id],
        )?;
        if updated == 0 {
            bail!("Only Pending or Ordered requests can be cancelled.");
        }
        Ok(())
    }

    pub fn list_requests(&self) -> Result<Vec<ToolRequest>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                r.id, r.request_kind, r.tool_id,
                t.code, t.name, t.central_qty,
                r.new_tool_code, r.new_tool_name,
                r.workbench_id, wb.code, wb.name,
                r.quantity, r.estimated_unit_cost_cents,
                r.priority, r.status, r.requester_note,
                r.created_at, r.resolved_at
             FROM tool_requests r
             LEFT JOIN tools t ON t.id = r.tool_id
             LEFT JOIN workbenches wb ON wb.id = r.workbench_id
             ORDER BY
                CASE r.status
                    WHEN 'Pending' THEN 0
                    WHEN 'Ordered' THEN 1
                    ELSE 2
                END ASC,
                r.id DESC",
        )?;

        let rows = stmt
            .query_map([], |row| {
                let kind_str: String = row.get(1)?;
                let prio_str: String = row.get(13)?;
                let status_str: String = row.get(14)?;
                Ok(ToolRequest {
                    id: row.get(0)?,
                    request_kind: RequestKind::from_db_str(&kind_str),
                    tool_id: row.get(2)?,
                    tool_code: row.get(3)?,
                    tool_name: row.get(4)?,
                    tool_central_qty: row.get(5)?,
                    new_tool_code: row.get(6)?,
                    new_tool_name: row.get(7)?,
                    workbench_id: row.get(8)?,
                    workbench_code: row.get(9)?,
                    workbench_name: row.get(10)?,
                    quantity: row.get(11)?,
                    estimated_unit_cost_cents: row.get(12)?,
                    priority: RequestPriority::from_str(&prio_str),
                    status: RequestStatus::from_str(&status_str),
                    requester_note: row.get(15)?,
                    created_at: row.get(16)?,
                    resolved_at: row.get(17)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Sample Data Seeder
    // -------------------------------------------------------------------------

    pub fn seed_sample_data(&self) -> Result<()> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tools", [], |r| r.get(0))?;
        if count > 0 {
            bail!("Catalog already contains data. Sample seed only runs on an empty catalog.");
        }

        let wb1 = self.save_workbench(
            None,
            "WSB001",
            "Assembly Bench 01",
            "Line A - Station 1",
        )?;
        let wb2 = self.save_workbench(
            None,
            "WSB002",
            "Assembly Bench 02",
            "Line A - Station 2",
        )?;
        let wb3 = self.save_workbench(None, "WSB003", "Calibration Station", "QA Bay 1")?;

        let t1 = self.save_tool(&ToolInput {
            id: None,
            code: "JIG-ALN-190".into(),
            name: "Optical Alignment Jig".into(),
            category: ToolCategory::Jig,
            description: "Precision anodized aluminum jig for distal lens alignment.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 42500,
            central_qty: 6,
            central_location: "SCA050-01-01-01".into(),
            min_central_qty: 2,
            work_standards: vec!["WS-001".into(), "WS-003".into()],
            models: vec!["MDL-190".into(), "MDL-290".into()],
        })?;

        let t2 = self.save_tool(&ToolInput {
            id: None,
            code: "TRQ-DRV-04".into(),
            name: "Micro Torque Driver 0.4 Nm".into(),
            category: ToolCategory::TorqueTool,
            description: "Calibrated preset torque driver for housing fasteners.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 18500,
            central_qty: 5,
            central_location: "SCA050-01-02-01".into(),
            min_central_qty: 2,
            work_standards: vec!["WS-001".into(), "WS-002".into()],
            models: vec!["MDL-190".into()],
        })?;

        let t3 = self.save_tool(&ToolInput {
            id: None,
            code: "FIX-CLM-02".into(),
            name: "Soft-Jaw Holding Fixture".into(),
            category: ToolCategory::Fixture,
            description: "Delrin-lined vise fixture used across all 3 standards.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 11200,
            central_qty: 2,
            central_location: "SCA050-01-03-01".into(),
            min_central_qty: 2, // Low stock!
            work_standards: vec!["WS-001".into(), "WS-002".into(), "WS-003".into()],
            models: vec!["MDL-190".into(), "MDL-290".into()],
        })?;

        let t4 = self.save_tool(&ToolInput {
            id: None,
            code: "GAU-FOC-01".into(),
            name: "Collimator Focus Gauge".into(),
            category: ToolCategory::Gauge,
            description: "Go/No-Go optical focus verification gauge.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 64000,
            central_qty: 1,
            central_location: "SCA050-02-01-01".into(),
            min_central_qty: 2, // Low stock!
            work_standards: vec!["WS-003".into()],
            models: vec!["MDL-290".into()],
        })?;

        let t5 = self.save_tool(&ToolInput {
            id: None,
            code: "BIT-HEX-09".into(),
            name: "0.9mm Precision Hex Bit (Pack)".into(),
            category: ToolCategory::Consumable,
            description: "Hardened S2 steel driver bit for micro-fasteners.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 1450,
            central_qty: 0, // Out of stock!
            central_location: "SCA050-02-02-01".into(),
            min_central_qty: 5,
            work_standards: vec!["WS-002".into()],
            models: vec!["MDL-190".into()],
        })?;

        let t6 = self.save_tool(&ToolInput {
            id: None,
            code: "HND-TWZ-ESD".into(),
            name: "ESD Ceramic Tip Tweezers".into(),
            category: ToolCategory::HandTool,
            description: "Non-magnetic ESD-safe tweezers for delicate ribbon placement.".into(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 3200,
            central_qty: 10,
            central_location: "SCA050-02-03-01".into(),
            min_central_qty: 3,
            work_standards: vec!["WS-001".into(), "WS-002".into()],
            models: vec!["MDL-190".into()],
        })?;

        // Deploy initial stock to workbenches
        self.move_central_to_workbench(t1, wb1, 2, None, "WSB001-01", "Initial station kit")?;
        self.move_central_to_workbench(t2, wb1, 1, None, "WSB001-02", "Initial station kit")?;
        self.move_central_to_workbench(t3, wb2, 1, None, "WSB002-01", "Line A Station 2 setup")?;
        self.move_central_to_workbench(t6, wb2, 2, None, "WSB002-02", "Line A Station 2 setup")?;
        self.move_central_to_workbench(t4, wb3, 1, None, "WSB003-01", "QA Bay calibration setup")?;

        // Sample requests
        self.create_internal_request(
            t2,
            wb2,
            1,
            RequestPriority::Normal,
            "Need extra torque driver for second operator on WB-02",
        )?;
        self.create_purchase_request(
            Some(t5),
            None,
            None,
            None,
            10,
            1450,
            RequestPriority::Urgent,
            "Central storage depleted; needed for WS-002 production run",
        )?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_comma_separated_models_work_standards_and_filters() -> Result<()> {
        let db = Database::open_in_memory()?;

        db.save_tool(&ToolInput {
            id: None,
            code: "T-SHARED".into(),
            name: "Shared Fixture".into(),
            category: ToolCategory::Fixture,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 5000,
            central_qty: 4,
            central_location: "A-1".into(),
            min_central_qty: 1,
            work_standards: vec!["WS-1".into(), "WS-2".into(), "WS-3".into()],
            models: vec!["M-100".into(), "M-200".into()],
        })?;

        db.save_tool(&ToolInput {
            id: None,
            code: "T-ONLY-WS3".into(),
            name: "Scope Gauge".into(),
            category: ToolCategory::Gauge,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 12000,
            central_qty: 2,
            central_location: "C-1".into(),
            min_central_qty: 1,
            work_standards: vec!["WS-3".into()],
            models: vec!["M-200".into(), "M-2000".into()],
        })?;

        db.save_tool(&ToolInput {
            id: None,
            code: "T-UNASSIGNED".into(),
            name: "Unmarked Holder".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 1000,
            central_qty: 1,
            central_location: "D-1".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec!["M-200".into()],
        })?;

        // Filter by WS-1 -> only T-SHARED (case-insensitive)
        let res_ws1 = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Specific("ws-1".into()),
            ..Default::default()
        })?;
        assert_eq!(res_ws1.len(), 1);
        assert_eq!(res_ws1[0].code, "T-SHARED");

        // Filter by WS-3 -> T-SHARED and T-ONLY-WS3
        let res_ws3 = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Specific("WS-3".into()),
            ..Default::default()
        })?;
        assert_eq!(res_ws3.len(), 2);

        // Filter by Unassigned -> only T-UNASSIGNED
        let res_unassigned = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Unassigned,
            ..Default::default()
        })?;
        assert_eq!(res_unassigned.len(), 1);
        assert_eq!(res_unassigned[0].code, "T-UNASSIGNED");

        // Filter by exact Model M-200 matches all 3; M-2000 matches only T-ONLY-WS3
        let res_m200 = db.list_tools(&ToolFilter {
            model: Some("M-200".into()),
            ..Default::default()
        })?;
        assert_eq!(res_m200.len(), 3);
        let res_m2000 = db.list_tools(&ToolFilter {
            model: Some("M-2000".into()),
            ..Default::default()
        })?;
        assert_eq!(res_m2000.len(), 1);
        assert_eq!(res_m2000[0].code, "T-ONLY-WS3");

        // Filter by search substring matches WS & model tokens
        let res_search = db.list_tools(&ToolFilter {
            search: "ws-2".into(),
            ..Default::default()
        })?;
        assert_eq!(res_search.len(), 1);
        assert_eq!(res_search[0].code, "T-SHARED");

        Ok(())
    }

    #[test]
    fn test_movements_valuation_and_overdraft_protection() -> Result<()> {
        let db = Database::open_in_memory()?;
        let wb1 = db.save_workbench(None, "WB-01", "Bench 1", "Bay A")?;
        let wb2 = db.save_workbench(None, "WB-02", "Bench 2", "Bay B")?;

        let t1 = db.save_tool(&ToolInput {
            id: None,
            code: "JIG-01".into(),
            name: "Main Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 10000, // $100.00
            central_qty: 5,
            central_location: "R-1".into(),
            min_central_qty: 2,
            work_standards: vec![],
            models: vec![],
        })?;

        // Move 3 from Central to WB-01
        db.move_central_to_workbench(t1, wb1, 3, None, "WSB001-02", "Deploy")?;
        let tool = db.get_tool(t1)?.unwrap();
        assert_eq!(tool.central_qty, 2);
        assert_eq!(tool.workbench_qty, 3);
        assert_eq!(tool.total_qty(), 5);
        assert_eq!(tool.total_value_cents(), 50000);
        // Low stock alert triggered because central_qty (2) <= min_central_qty (2)
        assert_eq!(db.list_low_stock_tools()?.len(), 1);

        // Overdraft central -> WB-02 (requesting 4 when only 2 left) must fail
        assert!(db.move_central_to_workbench(t1, wb2, 4, None, "", "Too many").is_err());

        // Move 1 from WB-01 to WB-02
        db.move_workbench_to_workbench(t1, wb1, wb2, 1, "WSB002-01", "Rebalance")?;
        let wb1_items = db.list_workbench_stock(Some(wb1))?;
        let wb2_items = db.list_workbench_stock(Some(wb2))?;
        assert_eq!(wb1_items[0].quantity, 2);
        assert_eq!(wb2_items[0].quantity, 1);

        // Return 1 from WB-01 back to Central
        db.move_workbench_to_central(t1, wb1, 1, "Return")?;
        let tool_after = db.get_tool(t1)?.unwrap();
        assert_eq!(tool_after.central_qty, 3);
        assert_eq!(tool_after.workbench_qty, 2);
        assert!(db.list_low_stock_tools()?.is_empty());

        let stats = db.get_dashboard_stats()?;
        assert_eq!(stats.central_units, 3);
        assert_eq!(stats.workbench_units, 2);
        assert_eq!(stats.total_value_cents, 50000);

        let movements = db.list_stock_movements(Some(t1), None, None, 20)?;
        assert_eq!(movements.len(), 4); // initial restock + C->W1 + W1->W2 + W1->C

        Ok(())
    }

    #[test]
    fn test_internal_and_purchase_request_workflows() -> Result<()> {
        let db = Database::open_in_memory()?;
        let wb1 = db.save_workbench(None, "WB-01", "Bench 1", "")?;

        let t1 = db.save_tool(&ToolInput {
            id: None,
            code: "TRQ-01".into(),
            name: "Torque Wrench".into(),
            category: ToolCategory::TorqueTool,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 8000,
            central_qty: 1,
            central_location: "C-1".into(),
            min_central_qty: 2,
            work_standards: vec![],
            models: vec![],
        })?;

        // Request 3 internally when central only has 1 -> fulfill should fail
        let req_internal =
            db.create_internal_request(t1, wb1, 3, RequestPriority::High, "Need 3")?;
        assert!(db.fulfill_internal_request(req_internal, "").is_err());

        // Create purchase request to restock 4 units
        let req_purchase = db.create_purchase_request(
            Some(t1),
            None,
            None,
            None,
            4,
            8500,
            RequestPriority::Urgent,
            "Restock",
        )?;
        db.mark_purchase_ordered(req_purchase)?;
        db.receive_purchase_request_existing(req_purchase, 4, Some(8500), "PO-123 received")?;

        let tool = db.get_tool(t1)?.unwrap();
        assert_eq!(tool.central_qty, 5);
        assert_eq!(tool.unit_cost_cents, 8500);

        // Now internal request for 3 can be fulfilled!
        db.fulfill_internal_request(req_internal, "Dispatched")?;
        let tool_after = db.get_tool(t1)?.unwrap();
        assert_eq!(tool_after.central_qty, 2);
        assert_eq!(tool_after.workbench_qty, 3);

        // Purchase request for a brand-new uncataloged tool
        let req_new = db.create_purchase_request(
            None,
            Some("GAU-NEW"),
            Some("New Depth Gauge"),
            None,
            2,
            9500,
            RequestPriority::Normal,
            "New gauge needed",
        )?;
        let new_id = db.receive_purchase_request_new_tool(
            req_new,
            &ToolInput {
                id: None,
                code: "GAU-NEW".into(),
                name: "New Depth Gauge".into(),
                category: ToolCategory::Gauge,
                description: "Digital depth gauge".into(),
                image_path: None,
                image_paths: Vec::new(),
                unit_cost_cents: 9500,
                central_qty: 2,
                central_location: "Shelf E-01".into(),
                min_central_qty: 1,
                work_standards: vec![],
                models: vec![],
            },
            "Arrived",
        )?;

        let created_tool = db.get_tool(new_id)?.unwrap();
        assert_eq!(created_tool.code, "GAU-NEW");
        assert_eq!(created_tool.central_qty, 2);

        Ok(())
    }

    #[test]
    fn test_sample_seed() -> Result<()> {
        let db = Database::open_in_memory()?;
        db.seed_sample_data()?;
        let stats = db.get_dashboard_stats()?;
        assert_eq!(stats.total_tools, 6);
        assert!(stats.total_alert_count() >= 2);
        assert_eq!(stats.pending_requests_count, 2);
        Ok(())
    }

    #[test]
    fn test_app_settings_persistence() -> Result<()> {
        let db = Database::open_in_memory()?;
        assert_eq!(db.get_setting("ui_theme")?, None);

        db.set_setting("ui_theme", "dark")?;
        db.set_setting("ui_typeface", "verdana")?;
        db.set_setting("ui_weight", "bold")?;
        db.set_setting("ui_font_scale", "1.10")?;

        assert_eq!(db.get_setting("ui_theme")?.as_deref(), Some("dark"));
        assert_eq!(db.get_setting("ui_typeface")?.as_deref(), Some("verdana"));
        assert_eq!(db.get_setting("ui_weight")?.as_deref(), Some("bold"));
        assert_eq!(db.get_setting("ui_font_scale")?.as_deref(), Some("1.10"));

        db.set_setting("ui_theme", "light")?;
        assert_eq!(db.get_setting("ui_theme")?.as_deref(), Some("light"));
        Ok(())
    }

    #[test]
    fn test_quick_reasons_seed_and_crud() -> Result<()> {
        let db = Database::open_in_memory()?;
        let seeded = db.list_quick_reasons()?;
        assert_eq!(seeded.len(), 16);
        assert_eq!(seeded[0].1, "Requotation");
        assert_eq!(seeded[15].1, "CCD Refurbishment");

        let custom_id = db.add_quick_reason("Calibration check")?;
        assert_eq!(db.list_quick_reasons()?.len(), 17);

        db.delete_quick_reason(custom_id)?;
        db.delete_quick_reason(seeded[0].0)?;
        assert_eq!(db.list_quick_reasons()?.len(), 15);

        db.restore_default_quick_reasons()?;
        let restored = db.list_quick_reasons()?;
        assert_eq!(restored.len(), 16);
        assert!(restored.iter().any(|(_, r)| r == "Requotation"));
        Ok(())
    }

    #[test]
    fn test_tool_multiple_images_and_migration() -> Result<()> {
        let db = Database::open_in_memory()?;

        // Simulate a legacy row with only tools.image_path populated
        let now = now_timestamp();
        db.conn.execute(
            "INSERT INTO tools (code, name, category, description, image_path, unit_cost_cents, central_qty, central_location, min_central_qty, created_at, updated_at)
             VALUES ('LEG-01', 'Legacy Tool', 'Jig', '', 'legacy.png', 1000, 1, 'A-1', 1, ?1, ?1)",
            params![now],
        )?;
        db.init_schema()?;
        let tools = db.list_tools(&ToolFilter::default())?;
        assert_eq!(tools[0].image_paths, vec!["legacy.png"]);
        assert_eq!(tools[0].image_path.as_deref(), Some("legacy.png"));

        // Save multiple ordered images
        let tid = db.save_tool(&ToolInput {
            id: None,
            code: "JIG-M1".into(),
            name: "Multi Image Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: vec![
                "JIG-M1_01.png".into(),
                "JIG-M1_02.png".into(),
                "JIG-M1_03.png".into(),
            ],
            unit_cost_cents: 5000,
            central_qty: 2,
            central_location: "R-1".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;
        let fetched = db.get_tool(tid)?.unwrap();
        assert_eq!(
            fetched.image_paths,
            vec!["JIG-M1_01.png", "JIG-M1_02.png", "JIG-M1_03.png"]
        );
        assert_eq!(fetched.image_path.as_deref(), Some("JIG-M1_01.png"));

        // Reorder via set_tool_images
        db.set_tool_images(tid, &["JIG-M1_03.png".into(), "JIG-M1_01.png".into()])?;
        assert_eq!(
            db.get_tool_images(tid)?,
            vec!["JIG-M1_03.png", "JIG-M1_01.png"]
        );
        let after = db.get_tool(tid)?.unwrap();
        assert_eq!(after.image_path.as_deref(), Some("JIG-M1_03.png"));
        Ok(())
    }

    #[test]
    fn test_import_tool_rows_upsert_and_filters() -> Result<()> {
        let db = Database::open_in_memory()?;

        let rows = vec![
            ImportedToolRow {
                code: "JA3943".into(),
                name: "Holder nut clamping BF2 JIG".into(),
                category: ToolCategory::Jig,
                work_standards: vec![],
                models: vec!["ENF-V2".into(), "ENF-VQ".into()],
                description: String::new(),
                central_qty: None,
                central_location: None,
                min_central_qty: None,
                unit_cost_cents: None,
            },
            ImportedToolRow {
                code: "JB2592".into(),
                name: "Lead wire holder".into(),
                category: ToolCategory::Fixture,
                work_standards: vec!["AFP20001".into()],
                models: vec!["BF-1TH190".into(), "ENF-V2".into()],
                description: String::new(),
                central_qty: Some(3),
                central_location: Some("R-02".into()),
                min_central_qty: Some(1),
                unit_cost_cents: Some(5000),
            },
        ];

        let summary = db.import_tool_rows(&rows)?;
        assert_eq!(summary.tools_created, 2);
        assert_eq!(summary.tools_updated, 0);

        // Filter by Model ENF-V2 returns BOTH JA3943 (unassigned WS!) and JB2592
        let by_enf = db.list_tools(&ToolFilter {
            model: Some("ENF-V2".into()),
            ..Default::default()
        })?;
        assert_eq!(by_enf.len(), 2);

        // Filter by Model BF-1TH190 returns only JB2592
        let by_bf = db.list_tools(&ToolFilter {
            model: Some("BF-1TH190".into()),
            ..Default::default()
        })?;
        assert_eq!(by_bf.len(), 1);
        assert_eq!(by_bf[0].code, "JB2592");

        // Filter by Work Standard = Unassigned returns only JA3943
        let unassigned = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Unassigned,
            ..Default::default()
        })?;
        assert_eq!(unassigned.len(), 1);
        assert_eq!(unassigned[0].code, "JA3943");

        // Filter by Work Standard = AFP20001 returns only JB2592
        let by_ws = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Specific("AFP20001".into()),
            ..Default::default()
        })?;
        assert_eq!(by_ws.len(), 1);
        assert_eq!(by_ws[0].code, "JB2592");

        // Filter by specific Jig / Tool ID
        let ja_id = unassigned[0].id;
        let by_jig = db.list_tools(&ToolFilter {
            tool_id: Some(ja_id),
            ..Default::default()
        })?;
        assert_eq!(by_jig.len(), 1);
        assert_eq!(by_jig[0].code, "JA3943");

        // Re-import preserves stock & unit cost on existing tool while merging new model & WS
        let mut updated_rows = rows.clone();
        updated_rows[1].models.push("CYF-VH".into());
        updated_rows[1].work_standards.push("AWA20002".into());
        updated_rows[1].central_qty = Some(99);
        let summary2 = db.import_tool_rows(&updated_rows)?;
        assert_eq!(summary2.tools_created, 0);
        assert_eq!(summary2.tools_updated, 2);

        let jb_after = db.get_tool(by_bf[0].id)?.unwrap();
        assert_eq!(jb_after.central_qty, 3);
        assert_eq!(jb_after.unit_cost_cents, 5000);
        assert_eq!(jb_after.models, vec!["BF-1TH190", "ENF-V2", "CYF-VH"]);
        assert_eq!(jb_after.work_standards, vec!["AFP20001", "AWA20002"]);
        Ok(())
    }

    #[test]
    fn test_multiple_central_storages_and_rename_cascade() -> Result<()> {
        let db = Database::open_in_memory()?;

        // SCA050 seeded by default
        let initial = db.list_central_storages()?;
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].code, "SCA050");

        // Add SCA051
        let s51 = db.save_central_storage(None, "sca051", "Secondary Cabinet", "Room B")?;

        db.save_tool(&ToolInput {
            id: None,
            code: "JIG-C50".into(),
            name: "Jig in 050".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 1000,
            central_qty: 2,
            central_location: "SCA050-01-02-05".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;
        let t51 = db.save_tool(&ToolInput {
            id: None,
            code: "JIG-C51".into(),
            name: "Jig in 051".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 1000,
            central_qty: 1,
            central_location: "SCA051-02-01-03".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;

        let list = db.list_central_storages()?;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].tool_count, 1);
        assert_eq!(list[1].tool_count, 1);

        // Rename SCA051 -> SCA055 and verify linked tool prefix cascades atomically
        db.save_central_storage(Some(s51), "SCA055", "Renamed Cabinet", "Room C")?;
        let updated_tool = db.get_tool(t51)?.unwrap();
        assert_eq!(updated_tool.central_location, "SCA055-02-01-03");
        Ok(())
    }

    #[test]
    fn test_workbench_stock_position_persistence() -> Result<()> {
        let db = Database::open_in_memory()?;
        let wb1 = db.save_workbench(None, "WSB001", "Bench 1", "Bay A")?;
        let wb2 = db.save_workbench(None, "WSB002", "Bench 2", "Bay B")?;
        let tid = db.save_tool(&ToolInput {
            id: None,
            code: "JC4081".into(),
            name: "Spirale / Coil Pipe".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 2500,
            central_qty: 4,
            central_location: "SCA050-01-02-05".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;

        db.move_central_to_workbench(tid, wb1, 2, None, "WSB001-02", "Deploy")?;
        let items1 = db.list_workbench_stock(Some(wb1))?;
        assert_eq!(items1[0].position, "WSB001-02");

        db.update_workbench_item_position(wb1, tid, "WSB001-04")?;
        let items1_after = db.list_workbench_stock(Some(wb1))?;
        assert_eq!(items1_after[0].position, "WSB001-04");

        db.move_workbench_to_workbench(tid, wb1, wb2, 1, "WSB002-01", "Shift")?;
        let items2 = db.list_workbench_stock(Some(wb2))?;
        assert_eq!(items2[0].position, "WSB002-01");
        Ok(())
    }

    #[test]
    fn test_exjig_generator_monotonic_across_delete_and_blank_save() -> Result<()> {
        let db = Database::open_in_memory()?;
        assert_eq!(db.peek_next_exjig_code()?, "EXJIG001");

        // Saving a new tool with empty code auto-assigns EXJIG001
        let t1 = db.save_tool(&ToolInput {
            id: None,
            code: String::new(),
            name: "Unmarked Alignment Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: vec![],
            unit_cost_cents: 0,
            central_qty: 1,
            central_location: "SCA050-01-01-01".into(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;
        assert_eq!(db.get_tool(t1)?.unwrap().code, "EXJIG001");
        assert_eq!(db.peek_next_exjig_code()?, "EXJIG002");

        // Deleting EXJIG001 must NOT re-issue EXJIG001
        db.delete_tool(t1)?;
        assert_eq!(db.peek_next_exjig_code()?, "EXJIG002");

        // Saving an explicit higher EXJIG010 advances next to EXJIG011
        db.save_tool(&ToolInput {
            id: None,
            code: "EXJIG010".into(),
            name: "Custom Jig 10".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            image_path: None,
            image_paths: vec![],
            unit_cost_cents: 0,
            central_qty: 1,
            central_location: String::new(),
            min_central_qty: 1,
            work_standards: vec![],
            models: vec![],
        })?;
        assert_eq!(db.peek_next_exjig_code()?, "EXJIG011");
        Ok(())
    }
}
