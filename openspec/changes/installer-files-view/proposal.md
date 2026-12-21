## Why

Setup files pile up on the PC (Downloads, copies on other folders, installer caches). There is no way to see them all in one place or to tell which ones are already installed, so old setups waste space and it is hard to know which installer to keep for a reinstall.

## What Changes

- New **Installers** view in Toolshed: every installer file on all fixed drives (.msi, .msix/.msixbundle, .appx/.appxbundle and setup .exe files), including installer caches (Windows Installer cache, Package Cache).
- Each file is tagged by comparing it with the current inventory: **Installed**, **Other version installed** (shows the installed version) or **Not installed**.
- Shows product name, version, publisher, size, date and location; filter by tag; search; sort.
- Actions: show in Explorer, move to the Recycle Bin (with confirmation).
- The list is kept between runs and refreshed in the background when the view opens; tags follow installs and uninstalls without a rescan.

## Capabilities

### New Capabilities
- `installer-files`: finding installer files on the PC, reading what they install, and tagging them against installed apps.

### Modified Capabilities
<!-- none -->

## Impact

- Rust: new `engine/installers.rs`; new commands `installers`, `recycle_installers` in `main.rs`; windows feature `Win32_System_ApplicationInstallationAndServicing` (msi.dll) in `Cargo.toml`.
- UI: new `InstallerList.svelte`, an `installers` view in the sidebar, `+page.svelte` switches the main pane.
- Data: `installers.json` in the app data folder (scan results).
