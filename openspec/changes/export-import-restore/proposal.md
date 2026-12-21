## Why

The point of Toolshed is to get a PC back after Windows is reinstalled. Account sync is not built yet, and some users never want an account. A file the user keeps (USB stick, cloud drive) is enough to carry the app list to a new Windows.

## What Changes

- **Export**: writes the user's apps to a JSON file in Documents\Toolshed, with how each can be reinstalled: a winget ID (from `winget list`), a package manager name (npm, pip, cargo, scoop, .NET tools, VS Code extensions), or manual. System parts, runtimes and company-managed apps are left out.
- **Import**: reads such a file and shows a preview: already installed, can install automatically, can run a setup file found on this PC, or manual. Nothing runs yet.
- **Restore**: after the user picks apps and confirms a permission dialog, installs them one by one (winget first, then packages, then setup files) with live progress and Cancel; then rescans.
- No account needed.

## Capabilities

### New Capabilities
- `export-import`: export the app list to a file, preview an imported file, reinstall chosen apps with permission.

### Modified Capabilities
<!-- none -->

## Impact

- Rust: new `engine/backup.rs`; commands `export_apps`, `import_preview`, `restore_start`, `restore_cancel`; new `Ev::Restore`; reuses `common::uninstall::run`, `is_safe_pkg_name`, `installers::base` and the stored installer list.
- UI: Export / Import in the sidebar, `RestoreDialog.svelte` (preview, permission, progress).
