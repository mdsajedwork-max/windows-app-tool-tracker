## Why

A last-used date alone does not tell whether an app is worth keeping. Dev tools like Node.js are rarely opened by hand but run all the time through other apps (VS Code, npm scripts), so they look unused and are easy to delete by mistake. Selecting an app should show how often it is used, whether directly or through other apps, and which apps depend on it.

## What Changes

- Toolshed records app launches itself while it runs (tray, started with Windows): each launch is **direct** (started from Start, Explorer, the taskbar or a terminal) or **indirect** (started by another app, which is remembered), plus running time per day.
- Windows' own history is read where it exists: UserAssist launch count and focus time (direct, no admin), Prefetch run count and last 8 run times (all launches, via the elevated helper; replaces the file-date shortcut).
- A use rate (runs per week) is computed from the best available data, with its basis shown.
- "Used by" and "Uses" links between apps: package-manager packages and their host tool, MSI runtime dependents, Store framework dependencies, and launchers seen by the recorder.
- The preview pane shows the usage and the links; the uninstall confirmation warns when other apps depend on an app.
- New setting: start with Windows (on by default, needed for recording).

## Capabilities

### New Capabilities
- `app-usage`: usage recording, Windows usage history, use rate, direct/indirect split, and app dependency links

### Modified Capabilities
<!-- none: app-usage-insights builds on the not-yet-archived app-inventory-foundation change -->

## Impact

- Rust: new `engine/recorder.rs` (process watcher), `engine/links.rs`; changes to `engine/usage.rs`, `engine/appx.rs`, `engine/cache.rs` (usage table), `cleanup.rs` (plan warning), `main.rs` (commands, autostart, flush on exit); helper `usage.rs` (Prefetch parsing) and `common::protocol` (`Resp::Usage` shape).
- UI: `PreviewPane.svelte` (Use and Used by sections), `SettingsDialog.svelte` (start with Windows).
- New Windows API features: ToolHelp, process query, `Wdk_Storage_FileSystem` (decompression). No new crates.
