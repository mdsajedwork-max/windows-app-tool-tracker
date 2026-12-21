## 1. Engine

- [x] 1.1 `engine/backup.rs`: winget table parser, export file, import preview with validation and setup lookup (D1–D4). Verify: unit tests for the table parser, method choice and validation; ignored diagnostic exports this PC.
- [x] 1.2 Restore runner with order, PATH refresh, winget codes, setup via ShellExecuteEx, cancel, `Ev::Restore`, rescan after (D5). Verify: unit test for ordering; run the exact winget command on an installed app (exit 0x8A15002B = already installed).

## 2. UI

- [x] 2.1 Sidebar Export / Import, RestoreDialog with preview, selection, permission step and live progress. Verify: `npm run check` has 0 errors.

## 3. Ship

- [x] 3.1 Build, install, export on this PC and check the file; import it back and check statuses.
