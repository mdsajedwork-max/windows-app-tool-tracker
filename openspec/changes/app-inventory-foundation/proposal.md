## Why

Tools, runtimes and dev packages pile up on a personal Windows PC from many installers (registry, Store, Scoop, npm, pip, cargo, portable exes) and get forgotten. There is no single fast view of everything installed, how much space each takes, or when it was last used, so cleanup is guesswork. This change builds the foundation: a deep, fast, live inventory with safe uninstall. The same inventory later drives Firebase sync and one-click restore after a Windows reinstall.

## What Changes

- New Windows desktop app: Rust engine + Tauri 2 shell + SvelteKit (adapter-static) UI, single exe, tray-resident so it opens instantly.
- Tiered, streaming scan engine: cached snapshot first, then registry apps, Store apps, dev-tool package managers (read from their files, never their CLIs), then a deep tier in the background. Results stream to the UI in coalesced batches.
- Live updates through change watchers (registry, AppX catalog, package folders) instead of rescans.
- Apps identified by native IDs (ProductCode, package family, package name) and shown as a tree (bundle with hidden child packages); updates, hotfixes and system components hidden by default.
- Deep tier through an on-demand elevated helper (one UAC prompt per session, fixed command set, user-only named pipe): NTFS file-index (MFT) scan for real sizes, portable exes and leftover folders; BAM and Prefetch for last-used data.
- Last-used shown with a confidence level combined from UserAssist, BAM and Prefetch.
- Cleanup: tag apps (keep / review / remove), multi-select, serial uninstall queue with per-item timeout and "needs your input" state, best-effort restore point, own uninstall log, leftover folders listed for manual removal (never auto-deleted). Protected list blocks removal of runtimes, drivers and system components.
- UI modelled on the Files app layout using the Trip Point tokens (forked into this repo): custom titlebar with Mica, sidebar (Views, Sources with counts and size bars, Sync placeholder, Saved filters, Settings), breadcrumb toolbar, virtualized details list, preview pane, activity flyout, status bar, liquid-glass floating selection bar.
- Design-system additions for desktop: row density token (32px compact / 40px comfortable, default comfortable; buttons stay 44px), `warn` and `protected` colour tokens, 16px content-pane radius, tabular numbers for sizes and dates.
- App opens on All apps, sorted least recently used first (proposed default; Home dashboard deferred).

Out of scope (later changes): Firebase account and sync, winget ID mapping and restore engine, settings backup/restore, Google Drive blob storage.

## Capabilities

### New Capabilities
- `app-scan`: tiered streaming scan of all install sources, snapshot cache, change watchers, native-ID identity and app tree.
- `deep-scan`: elevated helper, MFT file-index scan (sizes, portable exes, leftovers) and last-used signals with confidence.
- `app-cleanup`: tagging, protected list, serial uninstall queue, restore point, uninstall log, leftover listing.
- `app-shell-ui`: Files-style layout, virtualized list, preview pane, activity flyout, density setting, theme, desktop token additions.

### Modified Capabilities
- None (new project).

## Impact

- New repo layout: `src-tauri/` (engine, scanners, helper binary), `src/` (SvelteKit UI), `design/tokens.css` (forked from Trip Point).
- Dependencies: `windows`, `rayon`, `crossbeam-channel`, `jwalk`, `redb`, `serde`/`serde_json`, `tauri` 2; UI: SvelteKit, Tailwind v4, `@hugeicons/core-free-icons`.
- Needs admin (on demand) for deep scan and HKLM uninstalls; NTFS-only for the MFT scan (folder-walk fallback elsewhere).
- Risks: winget not used yet; Defender may flag raw volume reads (personal PC, accepted); uninstallers that ignore silent mode need user input.
