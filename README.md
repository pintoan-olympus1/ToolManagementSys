# Jigs & Tools Management System

A standalone, single-PC native Windows desktop application built with **Rust (`eframe`/`egui` + SQLite)** for managing workshop jigs, tools, work standards, storage movements, tool requests, and custom 80×30mm workshop labels.

## Features

### Module 1 — Tools Management
- **Catalog & Images**: Track tools/jigs with photos, categories, unit costs (exact integer cents), locations, and low-stock thresholds.
- **Models & Work Standards**: Configure many-to-many links between Product Models, Work Standards (`WS-001`, `WS-002`, `WS-003`), and required tools with cascading filters.
- **Central & Workbench Storage**: Atomic stock movements (`Central → Workbench`, `Workbench → Central`, `Workbench → Workbench`, restock/cycle-count adjustments) with an immutable ledger.
- **Alerts & Requests**: Low/out-of-stock alerts, internal transfer requests, and purchase/restock request workflows.

### Module 2 — Label Printer (80×30mm)
- **Return Label**: Interactive header, 7 checkboxes (`Sub`, `Final`, `NS`, `SP`, `Middle`, `Minor`, `EL`), inline `Reason`, `DATE` (`YYYY-MMM-DD`), `WORKSHOP TEC.`, and 16 SQLite-persisted Quick Reasons with management mode.
- **Text Only**: Free-form label editor with font family, size (`8–42 pt`), bold/italic/underline, and horizontal/vertical alignment.
- **Local Print**: Opens the browser print dialog formatted for `80mm × 30mm` with all outer and divider borders removed under `@media print`.

### Settings & In-App Updates
- **Appearance & Typography**: High-contrast Light/Dark theme, Windows font typeface (`Segoe UI`, `Verdana`, `Arial`, `Tahoma`, `Calibri`), weight (`Semibold`, `Bold`, `Regular`), and zoom (`85%–135%`), saved locally in SQLite.
- **GitHub Release Updater**: Open **Settings → Application Version & Updates** and click **Check for Updates** to check GitHub Releases on demand, inspect release notes, verify the SHA-256 checksum, download `jigs-and-tools.exe`, and restart automatically. (No background checks run on startup.)

## Local Data
On first launch, the application creates `./app_data/` next to `jigs-and-tools.exe` containing:
- `jigs_and_tools.db` (SQLite database)
- `images/` (imported tool photos)
- `label_print.html` (generated browser print file)

## Building From Source

### Standard Windows (with MSVC C++ Build Tools)
Produces a single self-contained `jigs-and-tools.exe` with statically linked SQLite:
```powershell
cargo test --locked --features bundled-sqlite
cargo build --release --locked --features bundled-sqlite
```

### Without MSVC Build Tools (GNU + `sqlite3.dll`)
```powershell
cargo test
cargo build --release
```
Keep `sqlite3.dll` alongside `jigs-and-tools.exe` when building with default features.

## Publishing a New Release
GitHub Actions (`.github/workflows/release.yml`) automatically tests, builds the standalone `jigs-and-tools.exe` (`--features bundled-sqlite`), generates `SHA256SUMS.txt` and `ToolManagementSys-vX.Y.Z-windows-x64.zip`, and publishes a GitHub Release whenever either:
1. You bump `version = "X.Y.Z"` in `Cargo.toml` and push to `main`, or
2. You push a Git tag matching `v*` (for example: `git tag v0.2.0` and `git push origin v0.2.0`).

Once published, users can install the new version from inside the app under **Settings → Check for Updates**.
