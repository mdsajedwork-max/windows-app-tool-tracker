## 1. Recording

- [x] 1.1 Shared exe-to-app matcher in `engine/usage.rs` (exact exe, longest install-folder prefix, AppX family); verify existing last-used tests still pass
- [x] 1.2 `engine/recorder.rs`: 2 s ToolHelp poll, new-pid path query with creation time, direct/indirect rule, same-app children skipped, running seconds per day; verify a unit test of the classification and day bucketing
- [x] 1.3 Usage table in redb with `recording_since`, 60 s flush and flush on exit, 400-day pruning; verify a round-trip test
- [ ] 1.4 Start with Windows (HKCU Run `--hidden`, on by default, off sticks) with a Settings toggle; verify the Run value appears and is removed when turned off

## 2. Windows history

- [x] 2.1 UserAssist run count and focus time per app (max over entries); verify on this PC that a Start-menu app shows a launch count
- [ ] 2.2 Helper Prefetch parser (MAM decompress, run count, last 8 run times, exe path) replacing the file-date shortcut; verify a unit test on a synthetic uncompressed record and, elevated, that `node.exe` or another tool shows run times

## 3. Links and report

- [x] 3.1 `engine/links.rs`: package hosts, MSI dependents, Store dependencies (`uses` filled by the AppX scanner), recorder launchers; verify tests for package host matching and dependent inversion
- [x] 3.2 `get_usage(id)` report: direct/indirect 7 and 30 days, 12 weeks, running time, launchers, Windows figures, rate with basis, used by, uses; verify a test of rate basis selection
- [x] 3.3 Uninstall plan warning "Used by ..." for apps with links; verify the plan test

## 4. UI

- [x] 4.1 Preview pane "Use" section (rate, direct vs indirect, 12-week bars, running time, launchers, Windows data with sources) and "Used by / Uses" lists with click-through; verify on Node.js or Git on this PC
- [ ] 4.2 Release build; verify recording works from the installed exe (launch an app, see the count rise after 2 s)
