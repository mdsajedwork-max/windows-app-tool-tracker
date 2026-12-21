## Why

The Installers view lists hundreds of setup files but does not say which ones matter. Old versions and duplicate downloads pile up, and it is not obvious which to keep for a reinstall and which are safe to remove.

## What Changes

- Every installer gets advice with a one-line reason: **Keep**, **Delete**, **Review** or **System** (used by Windows or an app; never suggested for deletion).
- Per product, the newest setup is kept; older versions, duplicate copies and setups in temp folders are suggested for deletion.
- A cleanup helper banner in the Installers view shows how many files and how much space the suggestions free, selects them all in one click for a bulk move to the Recycle Bin, and can filter the list to the suggestions.
- The confirm dialog lists each file with its reason; any file can be unselected before confirming.

## Capabilities

### New Capabilities
- `installer-cleanup-advice`: keep/delete advice for installer files and bulk removal of the suggested ones.

### Modified Capabilities
<!-- none -->

## Impact

- Rust: `engine/installers.rs` (advice computed with the tags; two new fields on each installer).
- UI: `InstallerList.svelte` (advice column, helper banner, filter, reasons in the confirm dialog), `types.ts`.
