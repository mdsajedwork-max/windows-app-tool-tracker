## Context

Toolshed knows every installed app but not how to install it. `winget list`, when its output is piped, prints untruncated Name / Id / Version / Available / Source columns; rows with source `winget` or `msstore` have a reinstallable ID, and the name equals the app's uninstall DisplayName. Package apps (`Source::Pkg`) already carry manager and package name.

## Goals / Non-Goals

**Goals:** a portable file without an account; nothing installs without preview and confirmation; reuse the uninstall runner (waits for child processes, detects windows that need input).

**Non-Goals:** app settings backup, Toolshed tags/preferences in the file, Firebase sync, choco installs (need admin), go tools, portable apps (files, not installs).

## Decisions

- **D1 winget mapping.** Export runs `winget list --accept-source-agreements --disable-interactivity`, finds the header line, slices rows by the header's column offsets (in chars), keeps rows whose Source is winget or msstore, and matches them to apps by normalised name. Unmatched rows are not exported (they are runtimes, company or system apps that were left out on purpose). ponytail: column parsing; switch to the WinGet COM API if a winget release changes the table.
- **D2 File.** `Documents\Toolshed\Toolshed apps <computer> <date>.json` (known-folder path, so a OneDrive-redirected Documents works), pretty JSON, then revealed. Import reads the file in the webview (`<input type="file">`) and passes the text, so no dialog plugin is needed.
- **D3 Preview.** Installed when an app here has the same `installers::base` name, or the same package manager and name. Setup when Manual and the stored installer list has an exe/msi with the same base name (newest wins). The parsed file is kept in a static; restore only takes indexes into it.
- **D4 Validation.** Format/version checked; winget IDs limited to `[A-Za-z0-9.+_-]`, package names to `is_safe_pkg_name`, managers to an allow list; anything else becomes Manual.
- **D5 Runner.** One background thread, order winget → npm/pip/cargo/scoop/dotnet/vscode → setup. Before each package install the process PATH is rebuilt from the machine and user Environment keys, so a runtime installed earlier in the queue is found. winget: `--exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity`; exit codes 0x8A15002B / 0x8A150061 (already installed / no newer) count as done. Setup files open through ShellExecuteEx (UAC when needed) and are waited for up to 30 minutes. Progress goes out as `Ev::Restore { idx, state, msg }`.

## Risks / Trade-offs

- Each machine-wide winget install may show its own UAC prompt → the permission dialog says so; the runner shows "needs input" while a window is open.
- Name mismatch between winget and the uninstall entry (rare) → that app exports as Manual.
