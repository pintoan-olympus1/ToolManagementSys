# Project Memory & Decision Log

## 1. Project Overview
- **Name / Purpose**: Jigs & Tools Management System — standalone single-PC native Windows desktop application for managing manufacturing jigs & tools, product models, work standards, central & workbench storage, stock movements, low-storage alerts, and internal/purchase tool requests.
- **Current Phase**: MVP Complete (Built & Verified).

## 2. Architecture & Tech Stack
- **Languages & Frameworks**: Rust (`edition = "2021"`, `stable-x86_64-pc-windows-gnu` with `rust-lld`), `eframe` / `egui` 0.31 (`egui_extras` 0.31) with `glow` renderer, `rusqlite` 0.31 + `libsqlite3-sys` 0.28 (`bundled_bindings`, linked to local `sqlite3.dll`).
- **Key Libraries / Tooling**: `rfd` 0.15 (native Windows file dialog), `image` 0.25 (PNG/JPEG/WEBP/BMP thumbnailing & texture decode), `webbrowser` 1.2 + `url` 2.5 (local browser print window), `chrono` 0.4, `uuid` 1.0, `anyhow` 1.0.
- **Folder Structure Patterns**:
  - `src/main.rs`: Windows subsystem & `app_data` path resolution
  - `src/models.rs`: Domain structs, enums, integer-cent currency helpers
  - `src/db.rs`: SQLite schema, atomic transactions, CRUD, and unit tests
  - `src/image_store.rs`: Local image copy/resize and `egui::TextureHandle` cache
  - `src/label_printer.rs`: 80×30mm Return Label & Text Only models, 16 Quick Reasons, and borderless HTML local print generator
  - `src/updater.rs`: On-demand GitHub Releases updater (semver comparison, SHA-256 verification, safe Windows self-replacement & relaunch)
  - `src/app.rs`: Root `eframe::App` state, module switcher (`Tools Management` / `Label Printer`), navigation, and toast notifications
  - `src/ui/`: Modular screens (`dashboard.rs`, `catalog.rs`, `standards.rs`, `storage.rs`, `requests.rs`, `settings.rs`, `printer.rs`, `mod.rs`)

## 3. Key Decisions & ADRs (Architecture Decision Records)
- **[2026-12-21] GitHub Repository, Automated Release Workflow & Settings In-App Updater**:
  - **Context**: User linked `https://github.com/pintoan-olympus1/ToolManagementSys.git`, requested a GitHub Actions workflow to build new releases when a new version is pushed, and requested in-app updating triggered explicitly from Settings.
  - **Decision**: Added optional `bundled-sqlite = ["rusqlite/bundled"]` Cargo feature (local PC keeps `default = []` with `sqlite3.dll`; GitHub Actions `windows-latest` compiles a single self-contained `.exe`), `.github/workflows/release.yml` (publishes `jigs-and-tools.exe`, zip, and `SHA256SUMS.txt` on `Cargo.toml` version bump to `main` or `v*` tag push), and `src/updater.rs` using `ureq` (`native-tls`/Windows SChannel), `semver`, `serde_json`, and `sha2`. Update checks run strictly on demand in **Settings → Application Version & Updates**. Machine-specific `.cargo/config.toml`, `rust-toolchain.toml`, local binaries, and `app_data/` are gitignored.
  - **Trade-offs / Consequences**: No background network calls on startup; single-file release updates verify PE `MZ` header and SHA-256 digest before swapping executables and relaunching cleanly.
- **[2026-12-16] Module 2 — Label Printer (`80×30mm`) with Borderless Local Browser Print**:
  - **Context**: User requested a 2nd module for workshop label printing featuring an interactive `Return Label` (`80×30mm`) with 7 checkboxes, `Reason`, `DATE` (`YYYY-MMM-DD`), `WORKSHOP TEC.`, 16 Quick Reasons, a configurable `Text Only` label mode, and `Local Print` opening the browser print dialog without outer/section borders when printed.
  - **Decision**: Added `ActiveModule` switcher (`Tools Management` / `Label Printer`) in `src/app.rs`, `src/label_printer.rs` (models, 16 default Quick Reasons, `@page { size: 80mm 30mm; margin: 0; }` HTML generator with `@media print` removing all outer/divider borders, and `webbrowser` launch), SQLite `label_quick_reasons` CRUD in `src/db.rs`, and `src/ui/printer.rs`.
  - **Trade-offs / Consequences**: Zero native Windows spooler driver complexity; works with any thermal/label printer via standard browser print dialog while keeping crisp black-on-white inline preview in both Light and Dark app themes.
- **[2026-12-14] Native Rust Desktop GUI (`eframe`/`egui` + Bundled SQLite)**:
  - **Context**: User requested a single-PC Rust desktop app with no authentication or remote access.
  - **Decision**: Use `eframe`/`egui` 0.31 with `rusqlite` (`bundled`) compiled into a single standalone `.exe`, storing runtime data in `./app_data/jigs_and_tools.db` and `./app_data/images/`.
  - **Trade-offs / Consequences**: Zero external runtime or DLL dependencies; images are decoded via the `image` crate into `egui::ColorImage` textures to avoid `file://` URI issues on Windows paths with spaces.
- **[2026-12-14] Exact Integer-Cent Cost Representation**:
  - **Context**: Tool unit costs and total inventory valuation require exact arithmetic without floating-point rounding drift.
  - **Decision**: Store all costs in SQLite as `INTEGER` cents (`unit_cost_cents`, `estimated_unit_cost_cents`).
  - **Trade-offs / Consequences**: Simple exact sums (`(central_qty + workbench_qty) * unit_cost_cents`) formatted cleanly in UI.
- **[2026-12-14] Many-to-Many Linked Models <-> Work Standards <-> Tools**:
  - **Context**: Work standards act as reference procedures (`WS-001`, `WS-002`, `WS-003`) linked to product models, where a single tool can be shared across multiple work standards and users filter by Model -> Work Standard.
  - **Decision**: Join tables `model_work_standards` and `tool_work_standards` (with `required_qty`) support cascading filter queries and kit readiness/cost calculations.
  - **Trade-offs / Consequences**: Enables bidirectional configuration from either the Tool editor or Work Standards configurator.
- **[2026-12-14] Dedicated Settings Tab with SQLite Persistence**:
  - **Context**: User wanted theme and font controls moved out of the top header bar into a dedicated Settings area.
  - **Decision**: Added `AppTab::Settings` (`src/ui/settings.rs`) with Light/Dark theme selection, Font Typeface (`Segoe UI`, `Verdana`, `Arial`, `Tahoma`, `Calibri`), Font Weight (`Semibold`, `Bold`, `Regular`), Font Scale (`85%–135%`), and Live Preview, persisted in SQLite `app_settings` (`ui_theme`, `ui_typeface`, `ui_weight`, `ui_font_scale`).
  - **Trade-offs / Consequences**: Clean header bar and automatic retention of appearance preferences across restarts.
- **[2026-12-14] High-Contrast Light/Dark Theme, Native Segoe UI Fonts & Live Font Scaling**:
  - **Context**: Default `egui` used dim gray widget strokes and `Ubuntu-Light.ttf` (300 weight), making text look thin and low-contrast on Windows.
  - **Decision**: Load native Windows `Segoe UI Semibold` (`seguisb.ttf`) as default body font, `Segoe UI Bold` (`segoeuib.ttf`) as custom `FontFamily::Name("Bold")` for headings, buttons, badges, and codes, plus `Consolas Bold/Regular` for monospace, with a live `Font: Semibold / Bold / Regular` switcher alongside `Theme: Light / Dark` and `A- / 100% / A+` scale controls (`0.85x..=1.35x`).
  - **Trade-offs / Consequences**: Solid, crisp Windows typography with automatic fallback to built-in symbol/emoji fonts.
- **[2026-12-14] GNU Toolchain (`rust-lld` + `llvm-dlltool`) + Prebuilt `sqlite3.dll`**:
  - **Context**: Host PC has no MSVC C++ Build Tools (`cl.exe`/`link.exe`) or full MinGW (`as.exe`) installed, preventing C compilation (`rusqlite` `bundled`) and GNU `dlltool.exe`.
  - **Decision**: Pin `stable-x86_64-pc-windows-gnu` in `rust-toolchain.toml`, configure `.cargo/config.toml` with `-C linker=rust-lld` and `-C dlltool=.../llvm-dlltool.exe` (copied from `llvm-tools` `llvm-ar.exe` multicall binary), use `libsqlite3-sys` `bundled_bindings` with `sqlite3.dll` + `libsqlite3.dll.a` (from Python 3.14 SQLite 3.50.4), and call `rusqlite::ffi::sqlite3_initialize()` once via `std::sync::Once` because the prebuilt DLL uses `SQLITE_OMIT_AUTOINIT`.
  - **Trade-offs / Consequences**: Zero C compiler needed; `jigs-and-tools.exe` runs standalone alongside `sqlite3.dll` in the workspace root (only standard Windows system DLLs + `sqlite3.dll` required).
- **[2026-12-14] OneDrive-Safe Cargo Build Strategy**:
  - **Context**: Workspace resides inside OneDrive, where large `target/` directories cause sync contention and file-locking issues.
  - **Decision**: Direct `CARGO_TARGET_DIR` to a local scratch folder outside OneDrive during builds, ignore `/target/` in `.gitignore`, and copy only the verified release `jigs-and-tools.exe` into the workspace root.
  - **Trade-offs / Consequences**: Fast incremental builds without OneDrive churn.

## 4. Known Constraints & Conventions
- Single-PC local app; no authentication or multi-user locking required.
- SQLite `PRAGMA foreign_keys = ON` and `PRAGMA journal_mode = WAL` enabled on startup.
- All stock transfers and request fulfillments run inside atomic SQLite transactions (`unchecked_transaction`) and record an immutable entry in `stock_movements`.

## 5. Current State & Next Steps
- **Completed**:
  - Domain models (`src/models.rs`), SQLite repository & atomic transactions (`src/db.rs`), local image store (`src/image_store.rs`), Module 1 (`Tools Management` + `Settings`), Module 2 (`Label Printer` 80×30mm Return Label & Text Only with 16 Quick Reasons and borderless browser `Local Print`), and on-demand GitHub Releases updater (`src/updater.rs`).
  - GitHub Actions release pipeline configured at `.github/workflows/release.yml` for `https://github.com/pintoan-olympus1/ToolManagementSys.git`.
  - Standalone release executable `jigs-and-tools.exe` built and placed in workspace root alongside `sqlite3.dll`.
- **Next Up**: Push new versions by bumping `version` in `Cargo.toml` on `main` (or pushing a `v*` tag); users install updates via Settings → Check for Updates. Optional future enhancements: CSV/Excel export, barcode/QR scanner input, preventive calibration/maintenance intervals.
