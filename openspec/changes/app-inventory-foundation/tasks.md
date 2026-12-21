Working name until branding is decided: product name and data folder come from one `APP_NAME` constant and `tauri.conf.json`.

## 1. Setup

- [x] 1.1 Check toolchain (Rust stable MSVC, Node LTS, WebView2) and verify `cargo --version`, `node --version` succeed
- [x] 1.2 Scaffold Tauri 2 + SvelteKit (adapter-static, `ssr = false`, Svelte 5, Tailwind v4) and verify `npm run tauri dev` opens an empty window
- [x] 1.3 Add the `helper` binary to the Cargo workspace and verify `cargo build --workspace` produces both exes
- [ ] 1.4 Fork Trip Point tokens into `design/tokens.css` with desktop additions (`--row-h` 40/32, `warn`, `protected`, tabular numbers) and update `DESIGN.md`; verify a test page renders both themes and both densities
- [ ] 1.5 Window setup: `decorations: false`, transparent, Mica, drag region; verify the window drags, resizes and shows Mica in light and dark

## 2. Engine core

- [x] 2.1 Define `App`, `AppId`, `Source`, `Size`, `LastUsed`, `Flags` and the `Scanner` trait with `ScanCtx` (sender, cancel flag, stamps); verify `cargo test` with an `AppId` stability test (same native id, different display name -> same id)
- [x] 2.2 Coalescer thread flushing batches every 32 ms or 500 items to a Tauri `Channel`; verify a test that sends 10,000 events produces at most ~20 batches and no lost items
- [x] 2.3 redb cache (apps, stamps, tags, uninstall_log, cache version); verify a round-trip test and that a version mismatch drops and rebuilds the cache
- [x] 2.4 Scan orchestrator: send cached apps as the first batch, run tiers in order on rayon, per-tier timing logs, cancel within 200 ms; verify a test with a fake slow scanner cancels in time

## 3. Fast tiers (app-scan)

- [ ] 3.1 Registry scanner for HKLM 64, HKLM 32 and HKCU uninstall keys with last-write stamps, update/hotfix/system flags and bundle-child parents; verify on this PC that tier 1 lists Python versions separately and logs under 300 ms
- [ ] 3.2 AppX scanner via `PackageManager` (current user) and Start menu shortcut resolver; verify Store apps appear and tier 2 logs under 1 s
- [ ] 3.3 WSL distro scanner (Lxss registry); verify installed distros appear (or none without error)
- [x] 3.4 Tier 3 file-based scanners: npm, pip, cargo, scoop, choco, dotnet tools, go, VS Code; verify each with a fixture folder test and that missing managers are skipped silently
- [ ] 3.5 Watchers: registry change notifications, AppX catalog events, folder watchers (1 s debounce), rescan tier 1 on resume and window show; verify installing and removing a small app updates the list within 5 s
- [x] 3.6 Per-source error isolation reported to the activity feed; verify a test with a scanner that fails on one entry still yields the rest

## 4. UI shell (app-shell-ui)

- [ ] 4.1 Layout: custom titlebar, sidebar (Views, Sources with counts and size bars, Sync placeholder, Saved filters, Settings), toolbar with breadcrumb, status bar; verify against the Files reference at 1280px and 1920px
- [ ] 4.2 Inventory store (`Map<AppId, App>` + derived sorted/filtered array) consuming batches; verify rows update in place without moving scroll or selection
- [ ] 4.3 Virtual list (fixed `--row-h`, overscan 10) with details columns, sortable headers, confidence marker; verify smooth scrolling with a 5,000-row fake dataset (no long tasks in the Performance panel)
- [ ] 4.4 Compact and grid view modes plus density setting; verify switching keeps the current item in view
- [ ] 4.5 Search filtering name, publisher, source; verify results update within 50 ms per keystroke on 5,000 rows
- [x] 4.6 Default landing: All apps sorted least-recently-used first, unknown after dated; verify on open
- [ ] 4.7 Lazy icon command (shell icon extraction, PNG disk cache) for visible rows only; verify icons appear while scrolling and come from cache on second launch
- [ ] 4.8 Preview pane (details, signals, tag, protected status, leftovers slot, Uninstall) with remembered toggle; verify for a registry app, a Store app and an npm package
- [ ] 4.9 Floating selection bar (liquid glass, solid under reduced transparency) and activity flyout with tier states and errors; verify with multi-select and a running scan
- [ ] 4.10 Keyboard: arrows, Space, Ctrl+A, Ctrl+F, Delete; visible focus; labels on icon buttons; verify a keyboard-only pass through select -> uninstall confirmation
- [ ] 4.11 Tray: close hides to tray, tray click shows window instantly, Quit in menu, hidden window created at startup; verify reopen shows the list with no loading state

## 5. Elevated helper (deep-scan)

- [ ] 5.1 Helper launch via `runas`, user-SID-restricted named pipe, length-prefixed JSON closed `Req` enum, 10-minute idle exit, exit with parent; verify one UAC per session, idle exit, and that a connection from another user is refused
- [ ] 5.2 UAC-declined fallback (estimated sizes, low-confidence usage, "Open vendor uninstaller"); verify by declining the prompt
- [ ] 5.3 Spike: raw `$MFT` reader (volume data, retrieval pointers, FILE record fixups, `$FILE_NAME`, `$DATA`, `$ATTRIBUTE_LIST`) building the parent tree with folder sizes; verify sizes for a test folder match a folder walk within 1% and full C: completes in under 10 s
- [ ] 5.4 Fallback to `FSCTL_ENUM_USN_DATA` (names only) if 5.3 stalls, and `jwalk` folder walk for non-NTFS volumes; verify on a USB drive formatted exFAT
- [ ] 5.5 Measured sizes for install folders, portable exe detection with exclusion list, leftover folder candidates; verify a portable exe in `Downloads` is found and Windows folders are not listed
- [ ] 5.6 Deep tier at low priority with status-bar progress; verify the list scrolls smoothly during a full scan
- [ ] 5.7 Last-used signals: UserAssist (unelevated), BAM and Prefetch (helper, MAM decompress), path matching to apps, confidence rules; verify a recently launched app shows high confidence and a never-launched CLI shows unknown

## 6. Cleanup (app-cleanup)

- [ ] 6.1 Tags (keep, review, remove) stored by `AppId` with tag filters; verify a tag survives restart and an app update
- [ ] 6.2 Protected list (built-in patterns + `SystemComponent`) and per-app unlock; verify VC++ runtime shows protected with Uninstall disabled
- [ ] 6.3 Confirmation dialog with list, total size and warnings; verify nothing runs before confirm
- [ ] 6.4 Serial queue: silent preference order, helper for machine-wide, needs-your-input detection, 10-minute timeout, cancel remaining, reboot exit codes; verify with a silent MSI app, an interactive uninstaller and a cancelled queue
- [ ] 6.5 Verify-after-exit (entry gone from source) before marking done; verify an uninstaller that exits without removing is marked "still installed"
- [ ] 6.6 Restore point before multi-item machine-wide queues with the "continue without it" prompt; verify both when System Restore is on and off
- [ ] 6.7 Package-manager removal through each manager's CLI with "not available" failure; verify removing a global npm package and a VS Code extension
- [ ] 6.8 Uninstall log and history view; verify every attempt from 6.4-6.7 is listed with its result
- [ ] 6.9 Leftovers in the preview pane after uninstall, delete to Recycle Bin on confirm; verify a leftover folder lands in the Recycle Bin

## 7. Integration checks

- [ ] 7.1 Performance pass on this PC: cached list on open, tier 1 < 300 ms, tiers 1-3 < 3 s, 60 fps scrolling during deep scan; record timings in the change notes
- [ ] 7.2 Full flow: fresh install of the app -> scan -> tag -> bulk uninstall 3 test apps -> leftovers -> history; verify every step matches its spec scenarios
- [ ] 7.3 Build a release installer (`npm run tauri build`) and verify it installs and runs on a clean Windows 11 VM or Windows Sandbox
