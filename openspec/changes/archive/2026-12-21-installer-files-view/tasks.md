## 1. Engine

- [x] 1.1 `engine/installers.rs`: walk fixed drives with the skip rules (D1), setup .exe detection (D2) and metadata from MSI / version info / file name (D3); reuse stored metadata for unchanged files (D5). Verify: unit tests for file-name parsing and exe detection on a temp folder; ignored diagnostic prints count and time on this PC.
- [x] 1.2 Tagging against the inventory (D4). Verify: unit test covering same version, other version, product code, not installed and the short-name guard.

## 2. Commands

- [x] 2.1 `installers(refresh)` and `recycle_installers(paths)` in `main.rs` (D6). Verify: `cargo test` passes and `cargo build` has no warnings from the new code.

## 3. UI

- [x] 3.1 Installers sidebar entry, `InstallerList.svelte` with tag chips, search, sort, show in Explorer, Recycle with confirmation, scanning state (D7). Verify: `npm run check` has 0 errors.

## 4. Ship

- [x] 4.1 Build the setup, install it through the user's terminal, and check the installer list on this PC (counts per tag, a known installer tagged correctly).
