## Why

Uninstalled software leaves folders behind in AppData, ProgramData and Program Files, and running software piles up temp files, crash dumps and download caches. Toolshed only shows leftovers right after an uninstall it ran itself; there is no way to find older garbage.

## What Changes

- New **Cleaner** view: scans for junk and lists it in groups: left behind by uninstalled software, temporary files, crash dumps and error reports, download caches.
- Every item is rated **Safe** (selected after a scan), **Review** (looks like garbage but needs a manual look; never selected automatically, the reason is shown) or **Company** (locked).
- Cleaning moves items to the Recycle Bin; files in use are skipped and counted.
- Basic mode hides machine-wide leftovers (Program Files, ProgramData) and company items; Pro shows them. The backend enforces both.

## Capabilities

### New Capabilities
- `junk-cleaner`: find, rate and clean junk files.

### Modified Capabilities
<!-- none -->

## Impact

- Rust: new `engine/junk.rs`; commands `junk_scan`, `junk_clean`; reuses `common::is_safe_leftover`, `cleanup::delete_leftover`, `common::recycle`, the company check and the mode.
- UI: Cleaner item in the sidebar, `JunkList.svelte`, `junk.svelte.ts`.
