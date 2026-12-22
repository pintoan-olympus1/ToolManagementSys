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
    DashboardStats, MovementType, ProductModel, RequestKind, RequestPriority, RequestStatus,
    StockMovement, Tool, ToolCategory, ToolFilter, ToolInput, ToolModelLink, ToolRequest,
    ToolWorkStandardLink, WorkStandard, WorkStandardFilter, Workbench, WorkbenchStockItem,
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
            CREATE TABLE IF NOT EXISTS models (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                code        TEXT NOT NULL UNIQUE,
                name        TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                created_at  TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS work_standards (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                code        TEXT NOT NULL UNIQUE,
                title       TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                created_at  TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS model_work_standards (
                model_id         INTEGER NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                work_standard_id INTEGER NOT NULL REFERENCES work_standards(id) ON DELETE CASCADE,
                PRIMARY KEY (model_id, work_standard_id)
            );

            CREATE TABLE IF NOT EXISTS tools (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                code             TEXT NOT NULL UNIQUE,
                name             TEXT NOT NULL,
                category         TEXT NOT NULL DEFAULT 'Jig',
                description      TEXT NOT NULL DEFAULT '',
                image_path       TEXT,
                unit_cost_cents  INTEGER NOT NULL DEFAULT 0,
                central_qty      INTEGER NOT NULL DEFAULT 0,
                central_location TEXT NOT NULL DEFAULT '',
                min_central_qty  INTEGER NOT NULL DEFAULT 1,
                created_at       TEXT NOT NULL,
                updated_at       TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tool_work_standards (
                tool_id          INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                work_standard_id INTEGER NOT NULL REFERENCES work_standards(id) ON DELETE CASCADE,
                required_qty     INTEGER NOT NULL DEFAULT 1,
                PRIMARY KEY (tool_id, work_standard_id)
            );

            CREATE TABLE IF NOT EXISTS workbenches (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                code             TEXT NOT NULL UNIQUE,
                name             TEXT NOT NULL,
                location_area    TEXT NOT NULL DEFAULT '',
                default_model_id INTEGER REFERENCES models(id) ON DELETE SET NULL,
                created_at       TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS workbench_stock (
                workbench_id INTEGER NOT NULL REFERENCES workbenches(id) ON DELETE CASCADE,
                tool_id      INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                quantity     INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (workbench_id, tool_id)
            );

            CREATE TABLE IF NOT EXISTS tool_requests (
                id                        INTEGER PRIMARY KEY AUTOINCREMENT,
                request_kind              TEXT NOT NULL,
                tool_id                   INTEGER REFERENCES tools(id) ON DELETE SET NULL,
                new_tool_code             TEXT,
                new_tool_name             TEXT,
                workbench_id              INTEGER REFERENCES workbenches(id) ON DELETE SET NULL,
                work_standard_id          INTEGER REFERENCES work_standards(id) ON DELETE SET NULL,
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

            CREATE TABLE IF NOT EXISTS tool_models (
                tool_id  INTEGER NOT NULL REFERENCES tools(id) ON DELETE CASCADE,
                model_id INTEGER NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                PRIMARY KEY (tool_id, model_id)
            );

            CREATE INDEX IF NOT EXISTS idx_tools_code ON tools(code);
            CREATE INDEX IF NOT EXISTS idx_tools_central_qty ON tools(central_qty);
            CREATE INDEX IF NOT EXISTS idx_tws_ws ON tool_work_standards(work_standard_id);
            CREATE INDEX IF NOT EXISTS idx_mws_model ON model_work_standards(model_id);
            CREATE INDEX IF NOT EXISTS idx_tool_models_model ON tool_models(model_id);
            CREATE INDEX IF NOT EXISTS idx_ws_stock_tool ON workbench_stock(tool_id);
            CREATE INDEX IF NOT EXISTS idx_movements_tool ON stock_movements(tool_id);
            CREATE INDEX IF NOT EXISTS idx_movements_created ON stock_movements(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_requests_status ON tool_requests(status);
            CREATE INDEX IF NOT EXISTS idx_tool_images_tool ON tool_images(tool_id, sort_order, id);
            ",
        )?;
        // Non-destructive column migration for Excel import metadata fields on existing databases
        {
            let mut col_stmt = self.conn.prepare("PRAGMA table_info(tools)")?;
            let existing_cols: std::collections::HashSet<String> = col_stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<_, _>>()?;
            for col_name in ["process", "verification_status", "evidence_source"] {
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
    // Models CRUD
    // -------------------------------------------------------------------------

    pub fn list_models(&self) -> Result<Vec<ProductModel>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, code, name, description, created_at FROM models ORDER BY code ASC",
        )?;
        let mut models = stmt
            .query_map([], |row| {
                Ok(ProductModel {
                    id: row.get(0)?,
                    code: row.get(1)?,
                    name: row.get(2)?,
                    description: row.get(3)?,
                    work_standard_ids: Vec::new(),
                    created_at: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut link_stmt = self
            .conn
            .prepare("SELECT model_id, work_standard_id FROM model_work_standards")?;
        let links = link_stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
        for (model_id, ws_id) in links {
            map.entry(model_id).or_default().push(ws_id);
        }
        for model in &mut models {
            if let Some(ids) = map.remove(&model.id) {
                model.work_standard_ids = ids;
            }
        }
        Ok(models)
    }

    pub fn save_model(
        &self,
        id: Option<i64>,
        code: &str,
        name: &str,
        description: &str,
        work_standard_ids: &[i64],
    ) -> Result<i64> {
        let code = code.trim();
        let name = name.trim();
        if code.is_empty() || name.is_empty() {
            bail!("Model code and name are required.");
        }

        let tx = self.conn.unchecked_transaction()?;
        let now = now_timestamp();

        let model_id = if let Some(existing_id) = id {
            tx.execute(
                "UPDATE models SET code = ?1, name = ?2, description = ?3 WHERE id = ?4",
                params![code, name, description.trim(), existing_id],
            )
            .with_context(|| format!("Failed to update model '{}'", code))?;
            existing_id
        } else {
            tx.execute(
                "INSERT INTO models (code, name, description, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![code, name, description.trim(), now],
            )
            .with_context(|| format!("Model code '{}' already exists or is invalid", code))?;
            tx.last_insert_rowid()
        };

        tx.execute(
            "DELETE FROM model_work_standards WHERE model_id = ?1",
            params![model_id],
        )?;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO model_work_standards (model_id, work_standard_id) VALUES (?1, ?2)",
            )?;
            for &ws_id in work_standard_ids {
                ins.execute(params![model_id, ws_id])?;
            }
        }

        tx.commit()?;
        Ok(model_id)
    }

    pub fn delete_model(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM models WHERE id = ?1", params![id])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Work Standards CRUD & Linking
    // -------------------------------------------------------------------------

    pub fn list_work_standards(&self) -> Result<Vec<WorkStandard>> {
        self.query_work_standards(None)
    }

    #[cfg(test)]
    pub fn list_work_standards_for_model(&self, model_id: i64) -> Result<Vec<WorkStandard>> {
        self.query_work_standards(Some(model_id))
    }

    fn query_work_standards(&self, model_filter: Option<i64>) -> Result<Vec<WorkStandard>> {
        let mut standards = if let Some(model_id) = model_filter {
            let mut stmt = self.conn.prepare(
                "SELECT ws.id, ws.code, ws.title, ws.description, ws.created_at
                 FROM work_standards ws
                 INNER JOIN model_work_standards mws ON mws.work_standard_id = ws.id
                 WHERE mws.model_id = ?1
                 ORDER BY ws.code ASC",
            )?;
            let rows = stmt
                .query_map(params![model_id], |row| {
                    Ok(WorkStandard {
                        id: row.get(0)?,
                        code: row.get(1)?,
                        title: row.get(2)?,
                        description: row.get(3)?,
                        model_ids: Vec::new(),
                        created_at: row.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, code, title, description, created_at
                 FROM work_standards
                 ORDER BY code ASC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(WorkStandard {
                        id: row.get(0)?,
                        code: row.get(1)?,
                        title: row.get(2)?,
                        description: row.get(3)?,
                        model_ids: Vec::new(),
                        created_at: row.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };

        let mut link_stmt = self
            .conn
            .prepare("SELECT work_standard_id, model_id FROM model_work_standards")?;
        let links = link_stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
        for (ws_id, model_id) in links {
            map.entry(ws_id).or_default().push(model_id);
        }
        for ws in &mut standards {
            if let Some(ids) = map.remove(&ws.id) {
                ws.model_ids = ids;
            }
        }
        Ok(standards)
    }

    pub fn save_work_standard(
        &self,
        id: Option<i64>,
        code: &str,
        title: &str,
        description: &str,
        model_ids: &[i64],
        tool_links: Option<&[(i64, i64)]>,
    ) -> Result<i64> {
        let code = code.trim();
        let title = title.trim();
        if code.is_empty() || title.is_empty() {
            bail!("Work Standard code and title are required.");
        }

        let tx = self.conn.unchecked_transaction()?;
        let now = now_timestamp();

        let ws_id = if let Some(existing_id) = id {
            tx.execute(
                "UPDATE work_standards SET code = ?1, title = ?2, description = ?3 WHERE id = ?4",
                params![code, title, description.trim(), existing_id],
            )
            .with_context(|| format!("Failed to update Work Standard '{}'", code))?;
            existing_id
        } else {
            tx.execute(
                "INSERT INTO work_standards (code, title, description, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![code, title, description.trim(), now],
            )
            .with_context(|| format!("Work Standard code '{}' already exists or is invalid", code))?;
            tx.last_insert_rowid()
        };

        tx.execute(
            "DELETE FROM model_work_standards WHERE work_standard_id = ?1",
            params![ws_id],
        )?;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO model_work_standards (model_id, work_standard_id) VALUES (?1, ?2)",
            )?;
            for &model_id in model_ids {
                ins.execute(params![model_id, ws_id])?;
            }
        }

        if let Some(tools) = tool_links {
            tx.execute(
                "DELETE FROM tool_work_standards WHERE work_standard_id = ?1",
                params![ws_id],
            )?;
            let mut ins_tool = tx.prepare(
                "INSERT OR IGNORE INTO tool_work_standards (tool_id, work_standard_id, required_qty) VALUES (?1, ?2, ?3)",
            )?;
            for &(tool_id, req_qty) in tools {
                ins_tool.execute(params![tool_id, ws_id, req_qty.max(1)])?;
            }
        }

        tx.commit()?;
        Ok(ws_id)
    }

    pub fn delete_work_standard(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM work_standards WHERE id = ?1", params![id])?;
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
                t.process, t.verification_status, t.evidence_source
             FROM tools t
             LEFT JOIN workbench_stock wbs ON wbs.tool_id = t.id
             GROUP BY t.id
             ORDER BY t.code ASC",
        )?;

        let mut tools = stmt
            .query_map([], |row| {
                let category_str: String = row.get(3)?;
                Ok(Tool {
                    id: row.get(0)?,
                    code: row.get(1)?,
                    name: row.get(2)?,
                    category: ToolCategory::from_str(&category_str),
                    description: row.get(4)?,
                    process: row.get(13)?,
                    verification_status: row.get(14)?,
                    evidence_source: row.get(15)?,
                    image_path: row.get(5)?,
                    image_paths: Vec::new(),
                    unit_cost_cents: row.get(6)?,
                    central_qty: row.get(7)?,
                    central_location: row.get(8)?,
                    min_central_qty: row.get(9)?,
                    workbench_qty: row.get(10)?,
                    work_standards: Vec::new(),
                    models: Vec::new(),
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        // Attach work standard links
        let mut ws_stmt = self.conn.prepare(
            "SELECT tws.tool_id, ws.id, ws.code, ws.title, tws.required_qty
             FROM tool_work_standards tws
             INNER JOIN work_standards ws ON ws.id = tws.work_standard_id
             ORDER BY ws.code ASC",
        )?;
        let ws_rows = ws_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    ToolWorkStandardLink {
                        work_standard_id: row.get(1)?,
                        work_standard_code: row.get(2)?,
                        work_standard_title: row.get(3)?,
                        required_qty: row.get(4)?,
                    },
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut ws_map: HashMap<i64, Vec<ToolWorkStandardLink>> = HashMap::new();
        for (tool_id, link) in ws_rows {
            ws_map.entry(tool_id).or_default().push(link);
        }
        for tool in &mut tools {
            if let Some(links) = ws_map.remove(&tool.id) {
                tool.work_standards = links;
            }
        }

        // Attach linked models (union of direct tool_models + indirect tool_work_standards -> model_work_standards)
        let mut model_stmt = self.conn.prepare(
            "SELECT tm.tool_id, m.id, m.code, m.name
             FROM tool_models tm
             INNER JOIN models m ON m.id = tm.model_id
             UNION
             SELECT tws.tool_id, m.id, m.code, m.name
             FROM tool_work_standards tws
             INNER JOIN model_work_standards mws ON mws.work_standard_id = tws.work_standard_id
             INNER JOIN models m ON m.id = mws.model_id
             ORDER BY 3 ASC",
        )?;
        let model_rows = model_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    ToolModelLink {
                        model_id: row.get(1)?,
                        model_code: row.get(2)?,
                        model_name: row.get(3)?,
                    },
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut model_map: HashMap<i64, Vec<ToolModelLink>> = HashMap::new();
        for (tool_id, link) in model_rows {
            model_map.entry(tool_id).or_default().push(link);
        }
        for tool in &mut tools {
            if let Some(mut links) = model_map.remove(&tool.id) {
                links.sort_by(|a, b| a.model_code.cmp(&b.model_code));
                links.dedup_by_key(|m| m.model_id);
                tool.models = links;
            }
        }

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
            if let Some(model_id) = filter.model_id {
                if !t.models.iter().any(|m| m.model_id == model_id) {
                    return false;
                }
            }
            match filter.work_standard {
                WorkStandardFilter::All => {}
                WorkStandardFilter::Unassigned => {
                    if !t.work_standards.is_empty() {
                        return false;
                    }
                }
                WorkStandardFilter::Specific(ws_id) => {
                    if !t
                        .work_standards
                        .iter()
                        .any(|link| link.work_standard_id == ws_id)
                    {
                        return false;
                    }
                }
            }
            if !search_lower.is_empty() {
                let matches_text = t.code.to_lowercase().contains(&search_lower)
                    || t.name.to_lowercase().contains(&search_lower)
                    || t.description.to_lowercase().contains(&search_lower)
                    || t.process.to_lowercase().contains(&search_lower)
                    || t.verification_status.to_lowercase().contains(&search_lower)
                    || t.evidence_source.to_lowercase().contains(&search_lower)
                    || t.central_location.to_lowercase().contains(&search_lower)
                    || t.models.iter().any(|m| {
                        m.model_code.to_lowercase().contains(&search_lower)
                            || m.model_name.to_lowercase().contains(&search_lower)
                    })
                    || t.work_standards.iter().any(|l| {
                        l.work_standard_code.to_lowercase().contains(&search_lower)
                            || l.work_standard_title.to_lowercase().contains(&search_lower)
                    });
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

    pub fn save_tool(&self, input: &ToolInput) -> Result<i64> {
        let code = input.code.trim();
        let name = input.name.trim();
        if code.is_empty() || name.is_empty() {
            bail!("Tool code and name are required.");
        }
        if input.unit_cost_cents < 0 {
            bail!("Unit cost cannot be negative.");
        }
        if input.central_qty < 0 || input.min_central_qty < 0 {
            bail!("Quantities cannot be negative.");
        }

        let tx = self.conn.unchecked_transaction()?;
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
                     process = ?5, verification_status = ?6, evidence_source = ?7,
                     image_path = ?8, unit_cost_cents = ?9, central_qty = ?10,
                     central_location = ?11, min_central_qty = ?12, updated_at = ?13
                 WHERE id = ?14",
                params![
                    code,
                    name,
                    input.category.as_str(),
                    input.description.trim(),
                    input.process.trim(),
                    input.verification_status.trim(),
                    input.evidence_source.trim(),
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
                    (code, name, category, description, process, verification_status, evidence_source,
                     image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                     created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    code,
                    name,
                    input.category.as_str(),
                    input.description.trim(),
                    input.process.trim(),
                    input.verification_status.trim(),
                    input.evidence_source.trim(),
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

        tx.execute(
            "DELETE FROM tool_work_standards WHERE tool_id = ?1",
            params![tool_id],
        )?;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO tool_work_standards (tool_id, work_standard_id, required_qty)
                 VALUES (?1, ?2, ?3)",
            )?;
            for &(ws_id, req_qty) in &input.work_standard_links {
                ins.execute(params![tool_id, ws_id, req_qty.max(1)])?;
            }
        }

        tx.execute(
            "DELETE FROM tool_models WHERE tool_id = ?1",
            params![tool_id],
        )?;
        {
            let mut ins_m = tx.prepare(
                "INSERT OR IGNORE INTO tool_models (tool_id, model_id)
                 VALUES (?1, ?2)",
            )?;
            for &model_id in &input.model_ids {
                ins_m.execute(params![tool_id, model_id])?;
            }
        }

        tx.commit()?;
        Ok(tool_id)
    }

    /// Atomically imports parsed Excel tool rows, auto-creating missing Models & Work Standards,
    /// upserting Tools (preserving existing stock, bin, unit cost, and images), and merging links.
    pub fn import_tool_rows(&self, rows: &[ImportedToolRow]) -> Result<ImportSummary> {
        let tx = self.conn.unchecked_transaction()?;
        let now = now_timestamp();
        let mut summary = ImportSummary::default();

        // Preload existing models, work standards, and tools keyed by uppercase code
        let mut model_by_code: HashMap<String, i64> = {
            let mut s = tx.prepare("SELECT id, code FROM models")?;
            let pairs = s
                .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(0)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            pairs
                .into_iter()
                .map(|(c, id)| (c.trim().to_ascii_uppercase(), id))
                .collect()
        };

        let mut ws_by_code: HashMap<String, i64> = {
            let mut s = tx.prepare("SELECT id, code FROM work_standards")?;
            let pairs = s
                .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(0)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            pairs
                .into_iter()
                .map(|(c, id)| (c.trim().to_ascii_uppercase(), id))
                .collect()
        };

        let mut tool_by_code: HashMap<String, i64> = {
            let mut s = tx.prepare("SELECT id, code FROM tools")?;
            let pairs = s
                .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(0)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            pairs
                .into_iter()
                .map(|(c, id)| (c.trim().to_ascii_uppercase(), id))
                .collect()
        };

        for row in rows {
            let code = row.code.trim();
            if code.is_empty() {
                continue;
            }
            let code_key = code.to_ascii_uppercase();
            let name = if row.name.trim().is_empty() {
                code
            } else {
                row.name.trim()
            };

            let tool_id = if let Some(&existing_id) = tool_by_code.get(&code_key) {
                tx.execute(
                    "UPDATE tools
                     SET name = ?1,
                         process = CASE WHEN ?2 != '' THEN ?2 ELSE process END,
                         verification_status = CASE WHEN ?3 != '' THEN ?3 ELSE verification_status END,
                         evidence_source = CASE WHEN ?4 != '' THEN ?4 ELSE evidence_source END,
                         description = CASE WHEN ?5 != '' THEN ?5 ELSE description END,
                         updated_at = ?6
                     WHERE id = ?7",
                    params![
                        name,
                        row.process.trim(),
                        row.verification_status.trim(),
                        row.evidence_source.trim(),
                        row.description.trim(),
                        now,
                        existing_id
                    ],
                )?;
                summary.tools_updated += 1;
                existing_id
            } else {
                let central_qty = row.central_qty.unwrap_or(0).max(0);
                let min_central_qty = row.min_central_qty.unwrap_or(1).max(0);
                let unit_cost_cents = row.unit_cost_cents.unwrap_or(0).max(0);
                let central_location = row.central_location.as_deref().unwrap_or("").trim();

                tx.execute(
                    "INSERT INTO tools
                        (code, name, category, description, process, verification_status, evidence_source,
                         image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                         created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        code,
                        name,
                        row.category.as_str(),
                        row.description.trim(),
                        row.process.trim(),
                        row.verification_status.trim(),
                        row.evidence_source.trim(),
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
                tool_by_code.insert(code_key, new_id);
                summary.tools_created += 1;
                new_id
            };

            // Resolve / auto-create Models
            let mut resolved_model_ids = Vec::with_capacity(row.models.len());
            for model_code_raw in &row.models {
                let mc = model_code_raw.trim();
                if mc.is_empty() {
                    continue;
                }
                let mk = mc.to_ascii_uppercase();
                let mid = if let Some(&id) = model_by_code.get(&mk) {
                    id
                } else {
                    tx.execute(
                        "INSERT INTO models (code, name, description, created_at)
                         VALUES (?1, ?2, '', ?3)",
                        params![mc, mc, now],
                    )?;
                    let new_mid = tx.last_insert_rowid();
                    model_by_code.insert(mk, new_mid);
                    summary.models_created += 1;
                    new_mid
                };
                resolved_model_ids.push(mid);
                let inserted = tx.execute(
                    "INSERT OR IGNORE INTO tool_models (tool_id, model_id) VALUES (?1, ?2)",
                    params![tool_id, mid],
                )?;
                summary.links_added += inserted;
            }

            // Resolve / auto-create Work Standards and link Tool <-> WS and Model <-> WS
            for ws_code_raw in &row.work_standards {
                let wsc = ws_code_raw.trim();
                if wsc.is_empty() {
                    continue;
                }
                let wsk = wsc.to_ascii_uppercase();
                let ws_id = if let Some(&id) = ws_by_code.get(&wsk) {
                    id
                } else {
                    tx.execute(
                        "INSERT INTO work_standards (code, title, description, created_at)
                         VALUES (?1, ?2, '', ?3)",
                        params![wsc, wsc, now],
                    )?;
                    let new_ws_id = tx.last_insert_rowid();
                    ws_by_code.insert(wsk, new_ws_id);
                    summary.work_standards_created += 1;
                    new_ws_id
                };

                let ins_tws = tx.execute(
                    "INSERT OR IGNORE INTO tool_work_standards (tool_id, work_standard_id, required_qty)
                     VALUES (?1, ?2, 1)",
                    params![tool_id, ws_id],
                )?;
                summary.links_added += ins_tws;

                for &mid in &resolved_model_ids {
                    let ins_mws = tx.execute(
                        "INSERT OR IGNORE INTO model_work_standards (model_id, work_standard_id)
                         VALUES (?1, ?2)",
                        params![mid, ws_id],
                    )?;
                    summary.links_added += ins_mws;
                }
            }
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
                wb.id, wb.code, wb.name, wb.location_area, wb.default_model_id,
                m.code AS default_model_code,
                COALESCE(SUM(wbs.quantity), 0) AS total_units,
                COALESCE(SUM(wbs.quantity * t.unit_cost_cents), 0) AS total_value_cents,
                wb.created_at
             FROM workbenches wb
             LEFT JOIN models m ON m.id = wb.default_model_id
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
                    default_model_id: row.get(4)?,
                    default_model_code: row.get(5)?,
                    total_units: row.get(6)?,
                    total_value_cents: row.get(7)?,
                    created_at: row.get(8)?,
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
        default_model_id: Option<i64>,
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
                     SET code = ?1, name = ?2, location_area = ?3, default_model_id = ?4
                     WHERE id = ?5",
                    params![
                        code,
                        name,
                        location_area.trim(),
                        default_model_id,
                        existing_id
                    ],
                )
                .with_context(|| format!("Failed to update workbench '{}'", code))?;
            Ok(existing_id)
        } else {
            let now = now_timestamp();
            self.conn
                .execute(
                    "INSERT INTO workbenches (code, name, location_area, default_model_id, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![code, name, location_area.trim(), default_model_id, now],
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
                wbs.quantity
             FROM workbench_stock wbs
             INNER JOIN workbenches wb ON wb.id = wbs.workbench_id
             INNER JOIN tools t ON t.id = wbs.tool_id
             WHERE wbs.quantity > 0 AND wb.id = ?1
             ORDER BY wb.code ASC, t.code ASC"
        } else {
            "SELECT
                wb.id, wb.code, wb.name,
                t.id, t.code, t.name, t.category, t.image_path, t.unit_cost_cents,
                wbs.quantity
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

    pub fn move_central_to_workbench(
        &self,
        tool_id: i64,
        workbench_id: i64,
        qty: i64,
        reference_request_id: Option<i64>,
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
            "INSERT INTO workbench_stock (workbench_id, tool_id, quantity)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(workbench_id, tool_id) DO UPDATE SET quantity = quantity + excluded.quantity",
            params![workbench_id, tool_id, qty],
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
            "INSERT INTO workbench_stock (workbench_id, tool_id, quantity)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(workbench_id, tool_id) DO UPDATE SET quantity = quantity + excluded.quantity",
            params![to_wb_id, tool_id, qty],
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
        work_standard_id: Option<i64>,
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
                (request_kind, tool_id, workbench_id, work_standard_id, quantity,
                 estimated_unit_cost_cents, priority, status, requester_note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'Pending', ?8, ?9)",
            params![
                RequestKind::InternalTransfer.as_db_str(),
                tool_id,
                workbench_id,
                work_standard_id,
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
        work_standard_id: Option<i64>,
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
                (request_kind, tool_id, new_tool_code, new_tool_name, workbench_id, work_standard_id,
                 quantity, estimated_unit_cost_cents, priority, status, requester_note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'Pending', ?10, ?11)",
            params![
                RequestKind::PurchaseRestock.as_db_str(),
                tool_id,
                clean_new_code,
                clean_new_name,
                workbench_id,
                work_standard_id,
                quantity,
                estimated_unit_cost_cents,
                priority.as_str(),
                note.trim(),
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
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
        let code = new_tool.code.trim();
        let name = new_tool.name.trim();
        if code.is_empty() || name.is_empty() {
            bail!("New tool code and name are required.");
        }

        let tx = self.conn.unchecked_transaction()?;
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
        let primary_img = effective_images.first().cloned();
        tx.execute(
            "INSERT INTO tools
                (code, name, category, description, process, verification_status, evidence_source,
                 image_path, unit_cost_cents, central_qty, central_location, min_central_qty,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                code,
                name,
                new_tool.category.as_str(),
                new_tool.description.trim(),
                new_tool.process.trim(),
                new_tool.verification_status.trim(),
                new_tool.evidence_source.trim(),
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

        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO tool_work_standards (tool_id, work_standard_id, required_qty)
                 VALUES (?1, ?2, ?3)",
            )?;
            for &(ws_id, req_qty) in &new_tool.work_standard_links {
                ins.execute(params![new_tool_id, ws_id, req_qty.max(1)])?;
            }
        }

        {
            let mut ins_m = tx.prepare(
                "INSERT OR IGNORE INTO tool_models (tool_id, model_id) VALUES (?1, ?2)",
            )?;
            for &model_id in &new_tool.model_ids {
                ins_m.execute(params![new_tool_id, model_id])?;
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
                r.work_standard_id, ws.code,
                r.quantity, r.estimated_unit_cost_cents,
                r.priority, r.status, r.requester_note,
                r.created_at, r.resolved_at
             FROM tool_requests r
             LEFT JOIN tools t ON t.id = r.tool_id
             LEFT JOIN workbenches wb ON wb.id = r.workbench_id
             LEFT JOIN work_standards ws ON ws.id = r.work_standard_id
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
                let prio_str: String = row.get(15)?;
                let status_str: String = row.get(16)?;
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
                    work_standard_id: row.get(11)?,
                    work_standard_code: row.get(12)?,
                    quantity: row.get(13)?,
                    estimated_unit_cost_cents: row.get(14)?,
                    priority: RequestPriority::from_str(&prio_str),
                    status: RequestStatus::from_str(&status_str),
                    requester_note: row.get(17)?,
                    created_at: row.get(18)?,
                    resolved_at: row.get(19)?,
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

        let ws1 = self.save_work_standard(
            None,
            "WS-001",
            "Lens Alignment & Seating",
            "Primary optical lens seating and alignment fixture procedure.",
            &[],
            None,
        )?;
        let ws2 = self.save_work_standard(
            None,
            "WS-002",
            "Precision Torque Fastening",
            "Controlled micro-torque fastening sequence for housing screws.",
            &[],
            None,
        )?;
        let ws3 = self.save_work_standard(
            None,
            "WS-003",
            "Final Optical Calibration",
            "End-of-line focus gauge verification and seal test.",
            &[],
            None,
        )?;

        let mdl1 = self.save_model(
            None,
            "MDL-190",
            "Endoscope Series 190",
            "Main video endoscope assembly line",
            &[ws1, ws2, ws3],
        )?;
        let _mdl2 = self.save_model(
            None,
            "MDL-290",
            "Optical Module 290",
            "Compact distal optical sub-assembly",
            &[ws1, ws3],
        )?;

        let wb1 = self.save_workbench(
            None,
            "WB-01",
            "Assembly Bench 01",
            "Line A - Station 1",
            Some(mdl1),
        )?;
        let wb2 = self.save_workbench(
            None,
            "WB-02",
            "Assembly Bench 02",
            "Line A - Station 2",
            Some(mdl1),
        )?;
        let wb3 = self.save_workbench(
            None,
            "WB-03",
            "Calibration Station",
            "QA Bay 1",
            None,
        )?;

        let t1 = self.save_tool(&ToolInput {
            id: None,
            code: "JIG-ALN-190".into(),
            name: "Optical Alignment Jig".into(),
            category: ToolCategory::Jig,
            description: "Precision anodized aluminum jig for distal lens alignment.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 42500,
            central_qty: 6,
            central_location: "Rack A-01".into(),
            min_central_qty: 2,
            work_standard_links: vec![(ws1, 1), (ws3, 1)],
            model_ids: Vec::new(),
        })?;

        let t2 = self.save_tool(&ToolInput {
            id: None,
            code: "TRQ-DRV-04".into(),
            name: "Micro Torque Driver 0.4 Nm".into(),
            category: ToolCategory::TorqueTool,
            description: "Calibrated preset torque driver for housing fasteners.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 18500,
            central_qty: 5,
            central_location: "Cabinet B-02".into(),
            min_central_qty: 2,
            work_standard_links: vec![(ws2, 1), (ws1, 1)],
            model_ids: Vec::new(),
        })?;

        let t3 = self.save_tool(&ToolInput {
            id: None,
            code: "FIX-CLM-02".into(),
            name: "Soft-Jaw Holding Fixture".into(),
            category: ToolCategory::Fixture,
            description: "Delrin-lined vise fixture used across all 3 standards.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 11200,
            central_qty: 2,
            central_location: "Rack A-03".into(),
            min_central_qty: 2, // Low stock!
            work_standard_links: vec![(ws1, 1), (ws2, 1), (ws3, 1)],
            model_ids: Vec::new(),
        })?;

        let t4 = self.save_tool(&ToolInput {
            id: None,
            code: "GAU-FOC-01".into(),
            name: "Collimator Focus Gauge".into(),
            category: ToolCategory::Gauge,
            description: "Go/No-Go optical focus verification gauge.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 64000,
            central_qty: 1,
            central_location: "Safe C-01".into(),
            min_central_qty: 2, // Low stock!
            work_standard_links: vec![(ws3, 1)],
            model_ids: Vec::new(),
        })?;

        let t5 = self.save_tool(&ToolInput {
            id: None,
            code: "BIT-HEX-09".into(),
            name: "0.9mm Precision Hex Bit (Pack)".into(),
            category: ToolCategory::Consumable,
            description: "Hardened S2 steel driver bit for micro-fasteners.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 1450,
            central_qty: 0, // Out of stock!
            central_location: "Drawer D-11".into(),
            min_central_qty: 5,
            work_standard_links: vec![(ws2, 2)],
            model_ids: Vec::new(),
        })?;

        let t6 = self.save_tool(&ToolInput {
            id: None,
            code: "HND-TWZ-ESD".into(),
            name: "ESD Ceramic Tip Tweezers".into(),
            category: ToolCategory::HandTool,
            description: "Non-magnetic ESD-safe tweezers for delicate ribbon placement.".into(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 3200,
            central_qty: 10,
            central_location: "Drawer D-02".into(),
            min_central_qty: 3,
            work_standard_links: vec![(ws1, 1), (ws2, 1)],
            model_ids: Vec::new(),
        })?;

        // Deploy initial stock to workbenches
        self.move_central_to_workbench(t1, wb1, 2, None, "Initial station kit")?;
        self.move_central_to_workbench(t2, wb1, 1, None, "Initial station kit")?;
        self.move_central_to_workbench(t3, wb2, 1, None, "Line A Station 2 setup")?;
        self.move_central_to_workbench(t6, wb2, 2, None, "Line A Station 2 setup")?;
        self.move_central_to_workbench(t4, wb3, 1, None, "QA Bay calibration setup")?;

        // Sample requests
        self.create_internal_request(
            t2,
            wb2,
            Some(ws2),
            1,
            RequestPriority::Normal,
            "Need extra torque driver for second operator on WB-02",
        )?;
        self.create_purchase_request(
            Some(t5),
            None,
            None,
            None,
            Some(ws2),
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
    fn test_linked_models_work_standards_and_cascading_filter() -> Result<()> {
        let db = Database::open_in_memory()?;

        let ws1 = db.save_work_standard(None, "WS-1", "Prep", "", &[], None)?;
        let ws2 = db.save_work_standard(None, "WS-2", "Torque", "", &[], None)?;
        let ws3 = db.save_work_standard(None, "WS-3", "Inspect", "", &[], None)?;

        let m1 = db.save_model(None, "M-100", "Model A", "", &[ws1, ws2])?;
        let m2 = db.save_model(None, "M-200", "Model B", "", &[ws3])?;

        db.save_tool(&ToolInput {
            id: None,
            code: "T-SHARED".into(),
            name: "Shared Fixture".into(),
            category: ToolCategory::Fixture,
            description: String::new(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 5000,
            central_qty: 4,
            central_location: "A-1".into(),
            min_central_qty: 1,
            work_standard_links: vec![(ws1, 1), (ws2, 1), (ws3, 2)],
            model_ids: Vec::new(),
        })?;

        db.save_tool(&ToolInput {
            id: None,
            code: "T-ONLY-WS3".into(),
            name: "Scope Gauge".into(),
            category: ToolCategory::Gauge,
            description: String::new(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 12000,
            central_qty: 2,
            central_location: "C-1".into(),
            min_central_qty: 1,
            work_standard_links: vec![(ws3, 1)],
            model_ids: Vec::new(),
        })?;

        // Filter by WS-1 -> only T-SHARED
        let res_ws1 = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Specific(ws1),
            ..Default::default()
        })?;
        assert_eq!(res_ws1.len(), 1);
        assert_eq!(res_ws1[0].code, "T-SHARED");

        // Filter by WS-3 -> both T-SHARED and T-ONLY-WS3
        let res_ws3 = db.list_tools(&ToolFilter {
            work_standard: WorkStandardFilter::Specific(ws3),
            ..Default::default()
        })?;
        assert_eq!(res_ws3.len(), 2);

        // Filter by Model M-100 (linked to WS-1, WS-2) -> only T-SHARED
        let res_m1 = db.list_tools(&ToolFilter {
            model_id: Some(m1),
            ..Default::default()
        })?;
        assert_eq!(res_m1.len(), 1);
        assert_eq!(res_m1[0].code, "T-SHARED");

        // Filter by Model M-200 (linked to WS-3) -> both tools
        let res_m2 = db.list_tools(&ToolFilter {
            model_id: Some(m2),
            ..Default::default()
        })?;
        assert_eq!(res_m2.len(), 2);

        // Work standards for model M-100 should return WS-1 & WS-2
        let m1_ws = db.list_work_standards_for_model(m1)?;
        assert_eq!(m1_ws.len(), 2);

        Ok(())
    }

    #[test]
    fn test_movements_valuation_and_overdraft_protection() -> Result<()> {
        let db = Database::open_in_memory()?;
        let wb1 = db.save_workbench(None, "WB-01", "Bench 1", "Bay A", None)?;
        let wb2 = db.save_workbench(None, "WB-02", "Bench 2", "Bay B", None)?;

        let t1 = db.save_tool(&ToolInput {
            id: None,
            code: "JIG-01".into(),
            name: "Main Jig".into(),
            category: ToolCategory::Jig,
            description: String::new(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 10000, // $100.00
            central_qty: 5,
            central_location: "R-1".into(),
            min_central_qty: 2,
            work_standard_links: vec![],
            model_ids: Vec::new(),
        })?;

        // Move 3 from Central to WB-01
        db.move_central_to_workbench(t1, wb1, 3, None, "Deploy")?;
        let tool = db.get_tool(t1)?.unwrap();
        assert_eq!(tool.central_qty, 2);
        assert_eq!(tool.workbench_qty, 3);
        assert_eq!(tool.total_qty(), 5);
        assert_eq!(tool.total_value_cents(), 50000);
        // Low stock alert triggered because central_qty (2) <= min_central_qty (2)
        assert_eq!(db.list_low_stock_tools()?.len(), 1);

        // Overdraft central -> WB-02 (requesting 4 when only 2 left) must fail
        assert!(db.move_central_to_workbench(t1, wb2, 4, None, "Too many").is_err());

        // Move 1 from WB-01 to WB-02
        db.move_workbench_to_workbench(t1, wb1, wb2, 1, "Rebalance")?;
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
        let wb1 = db.save_workbench(None, "WB-01", "Bench 1", "", None)?;

        let t1 = db.save_tool(&ToolInput {
            id: None,
            code: "TRQ-01".into(),
            name: "Torque Wrench".into(),
            category: ToolCategory::TorqueTool,
            description: String::new(),
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
            image_path: None,
            image_paths: Vec::new(),
            unit_cost_cents: 8000,
            central_qty: 1,
            central_location: "C-1".into(),
            min_central_qty: 2,
            work_standard_links: vec![],
            model_ids: Vec::new(),
        })?;

        // Request 3 internally when central only has 1 -> fulfill should fail
        let req_internal =
            db.create_internal_request(t1, wb1, None, 3, RequestPriority::High, "Need 3")?;
        assert!(db.fulfill_internal_request(req_internal, "").is_err());

        // Create purchase request to restock 4 units
        let req_purchase = db.create_purchase_request(
            Some(t1),
            None,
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
                process: String::new(),
                verification_status: String::new(),
                evidence_source: String::new(),
                image_path: None,
                image_paths: Vec::new(),
                unit_cost_cents: 9500,
                central_qty: 2,
                central_location: "Shelf E-01".into(),
                min_central_qty: 1,
                work_standard_links: vec![],
                model_ids: Vec::new(),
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
            process: String::new(),
            verification_status: String::new(),
            evidence_source: String::new(),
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
            work_standard_links: vec![],
            model_ids: Vec::new(),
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
                process: "Repair / assembly".into(),
                verification_status: "Work standard unassigned".into(),
                evidence_source: "SM_ENF (pp. 48)".into(),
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
                process: "Repair / assembly".into(),
                verification_status: "Procedure association".into(),
                evidence_source: "SM_BF-190".into(),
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
        assert_eq!(summary.models_created, 3);
        assert_eq!(summary.work_standards_created, 1);

        let models = db.list_models()?;
        let enf_v2_id = models.iter().find(|m| m.code == "ENF-V2").unwrap().id;
        let bf_id = models.iter().find(|m| m.code == "BF-1TH190").unwrap().id;
        let ws_list = db.list_work_standards()?;
        let afp_id = ws_list.iter().find(|w| w.code == "AFP20001").unwrap().id;

        // Filter by Model ENF-V2 returns BOTH JA3943 (unassigned WS!) and JB2592
        let by_enf = db.list_tools(&ToolFilter {
            model_id: Some(enf_v2_id),
            ..Default::default()
        })?;
        assert_eq!(by_enf.len(), 2);

        // Filter by Model BF-1TH190 returns only JB2592
        let by_bf = db.list_tools(&ToolFilter {
            model_id: Some(bf_id),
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
            work_standard: WorkStandardFilter::Specific(afp_id),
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

        // Re-import preserves stock & unit cost on existing tool while merging new model
        let mut updated_rows = rows.clone();
        updated_rows[1].models.push("CYF-VH".into());
        updated_rows[1].central_qty = Some(99);
        let summary2 = db.import_tool_rows(&updated_rows)?;
        assert_eq!(summary2.tools_created, 0);
        assert_eq!(summary2.tools_updated, 2);
        assert_eq!(summary2.models_created, 1);

        let jb_after = db.get_tool(by_bf[0].id)?.unwrap();
        assert_eq!(jb_after.central_qty, 3);
        assert_eq!(jb_after.unit_cost_cents, 5000);
        assert_eq!(jb_after.models.len(), 3);
        Ok(())
    }
}
