## Context

Empty repo; only `DESIGN.md` (Trip Point design system: SvelteKit, Tailwind v4 tokens, liquid glass, Hugeicons, mobile-first). Target is the owner's personal Windows 11 PC, NTFS system drive, admin rights available on demand. See proposal.md for motivation and specs/ for required behaviour. Later changes (sync, restore, settings backup) reuse the inventory model defined here.

## Goals / Non-Goals

**Goals:**
- Cached list visible on window open; fresh registry apps in under 300 ms; everything but the deep tier in under 3 s.
- UI never blocks on the engine; 60 fps scrolling with 5,000 rows.
- Smallest possible elevated surface.

**Non-Goals:**
- Winget, Firebase, settings backup (later changes).
- Real-time process monitoring for usage (SRUM / ETW): too heavy for v1.
- Multi-user scanning (other Windows accounts' HKCU hives).
- Automatic leftover deletion or registry cleaning.

## Decisions

### 1. Repo layout: one Tauri app, two Rust binaries
```
src-tauri/
  src/main.rs           Tauri app: commands, channels, tray
  src/engine/           scanners, merge, cache, watchers
  src/helper_ipc.rs     client side of the helper pipe
  helper/               elevated helper binary (same workspace)
src/                    SvelteKit UI (adapter-static, ssr = false)
design/tokens.css       forked Trip Point tokens + desktop additions
```
Engine lives in the app crate as modules, not a separate library crate: one consumer, no reason to split. The helper is a separate small binary so the elevated process contains only helper code. *Alternative:* re-launch the whole app elevated. Rejected: WebView2 and the entire UI would run as admin.

### 2. Threads for scanning, tokio only where Tauri needs it
Scanning is blocking registry and file I/O. Each tier runs on a `rayon` pool; scanners send events on a `crossbeam-channel`. *Alternative:* async scanners. Rejected: no real async I/O for the registry, and `spawn_blocking` everywhere adds noise for nothing.

### 3. One `Scanner` trait
```rust
trait Scanner: Send + Sync {
    fn tier(&self) -> Tier;
    fn source(&self) -> SourceKind;
    fn scan(&self, ctx: &ScanCtx) -> Result<(), ScanError>; // ctx: sender, cancel flag, last-seen stamps
}
```
About 12 implementations (registry, appx, shortcuts, wsl, scoop, choco, npm, pip, cargo, dotnet, go, vscode). Per-entry errors are sent as events and the scan continues; only a source-level failure returns `Err`.

### 4. Streaming to the UI: coalesce, then one Tauri channel
A coalescer thread collects events and flushes a batch every 32 ms (or at 500 items) through a `tauri::ipc::Channel<Batch>`. A batch carries upserts, removals and tier progress. *Alternative:* one Tauri event per app. Rejected: thousands of IPC messages stall WebView2.

### 5. Data model and identity
```rust
struct App {
    id: AppId,                 // from native id, see below
    parent: Option<AppId>,     // bundle -> child tree
    name: String, publisher: Option<String>, version: Option<String>,
    source: Source,            // Registry{hive,key} | Appx{family} | Pkg{mgr,name} | Portable{path}
    install_dir: Option<PathBuf>,
    size: Size,                // Unknown | Estimated(u64) | Measured(u64)
    installed: Option<i64>,
    last_used: LastUsed,       // { at: Option<i64>, confidence: High|Low|Unknown, signals }
    uninstall: Uninstall,      // Silent | Interactive | PkgMgr | None
    flags: Flags,              // system, update, protected
}
```
`AppId` = hash of source kind + native id (registry key name / product code, package family, `mgr:name`, normalized portable path). Display names never feed identity, so version-in-name changes do not break tags. Bundle children come from `ParentKeyName`, `SystemComponent` and bundle-provider keys. *Alternative:* merge by normalized name + publisher. Rejected: wrongly merges side-by-side versions.

### 6. Cache: `redb`
One file in `%LOCALAPPDATA%\<app>\`. Tables: `apps` (AppId → bincode/serde App), `stamps` (source → last-write time), `tags`, `uninstall_log`. The window reads `apps` at startup and sends it as the first batch. *Alternative:* SQLite. Rejected for now: no queries needed beyond key lookups; redb is pure Rust and avoids a C build on Windows. Revisit if sync needs queries.

### 7. Incremental scanning and watchers
- Registry: `RegQueryInfoKeyW` last-write time per uninstall subkey; unchanged keys are reused from cache. `RegNotifyChangeKeyValue` on the three uninstall roots triggers a tier-1 rescan.
- AppX: `PackageCatalog` install and uninstall events.
- Package folders: `ReadDirectoryChangesW` (via the `notify` crate) on each manager's root, debounced 1 s, triggering that one scanner.
Watchers send to the same channel as scanners, so the UI path is identical.

### 8. Tier 3 reads files, never CLIs
| Source | File read |
|---|---|
| npm | `<prefix>/node_modules/*/package.json` (prefix from `npmrc` or default `%APPDATA%\npm`) |
| pip | `site-packages/*.dist-info/METADATA` for each Python found in tier 1 |
| cargo | `~/.cargo/.crates2.json` |
| scoop | `~/scoop/apps/*/current/manifest.json` |
| choco | `%ProgramData%\chocolatey\lib\*\*.nuspec` |
| dotnet tools | `~/.dotnet/tools/.store/*` |
| go | `%GOPATH%\bin\*.exe` |
| VS Code | `~/.vscode/extensions/extensions.json` |

Removal (app-cleanup) does use each manager's CLI; that is an explicit user action, not a scan.

### 9. Elevated helper
- Started with `ShellExecuteExW` verb `runas`; the app passes a random pipe name and its user SID.
- Named pipe with an ACL allowing only that SID; messages are length-prefixed JSON of a closed enum:
  ```rust
  enum Req { ScanVolumes{ cancel_id }, ReadUsage, Uninstall{ id: AppId }, RestorePoint{ desc }, Cancel{ id } }
  ```
- `Uninstall` re-resolves the app from the registry inside the helper and runs its stored command; UI text is never executed.
- Exits after 10 minutes idle or when the parent app's process exits.

*Alternative:* a Windows service. Rejected: always-on SYSTEM process for a personal tool is a bigger attack surface and install burden.

### 10. MFT scan
The helper opens the volume (`\\.\C:`), gets the `$MFT` location with `FSCTL_GET_NTFS_VOLUME_DATA` and its extents with `FSCTL_GET_RETRIEVAL_POINTERS`, then reads the `$MFT` sequentially in large chunks and parses FILE records (fixups, `$FILE_NAME` for name and parent, `$DATA` for size; `$ATTRIBUTE_LIST` for fragmented files). This is how WizTree gets a full-drive tree in seconds. It builds an in-memory parent tree, then:
- Sizes: summed bottom-up for every folder in one pass; app sizes are the sum of their install folder.
- Portable exes: `.exe` records not under any known install dir, `Windows`, `WinSxS`, `Program Files\WindowsApps`, package-manager roots or temp/cache folders.
- Leftovers: folders under `Program Files*`, `ProgramData`, `AppData\{Local,Roaming}` whose name matches an uninstalled app's name or publisher.
Folder walk with `jwalk` is the fallback for non-NTFS volumes and when the helper is unavailable (install dirs only).

*Alternative:* `jwalk` everywhere. Rejected as the default: 30-120 s for a full drive, and it misses portable tools in unexpected places.

### 11. Last-used signals
| Signal | Where | Elevated | Confidence |
|---|---|---|---|
| UserAssist | HKCU `...\Explorer\UserAssist\{GUID}\Count` (ROT13 names, FILETIME) | no | low |
| BAM | HKLM `SYSTEM\CurrentControlSet\Services\bam\State\UserSettings\<SID>` | yes | high |
| Prefetch | `C:\Windows\Prefetch\*.pf` (MAM-compressed; decompress with `RtlDecompressBufferEx`) | yes | high |

Signals are matched to apps by executable path under `install_dir` (and shortcut targets from tier 2). The most recent date wins; confidence = best signal present.

### 12. Uninstall queue
Lives in the app process; machine-wide items are sent to the helper one at a time. Order of preference: `QuietUninstallString`, `msiexec /x {code} /qn` for MSI, `UninstallString` (interactive), then `Remove-AppxPackage` equivalent through the PackageManager API for AppX, and the manager's CLI for packages. "Needs your input" is detected when the uninstaller process owns a visible top-level window. Completion is verified by re-reading the source. Restore point via `SRSetRestorePointW` in the helper.

### 13. Protected list
A built-in list shipped in the binary (publisher and name patterns: Microsoft Visual C++ redistributables, .NET runtimes, Windows SDK components, GPU/audio/chipset drivers, WebView2 Runtime, Edge, App Installer) plus `SystemComponent=1`. User unlocks are stored in `tags`.

### 14. UI stack
- SvelteKit with `adapter-static`, `ssr = false`, Svelte 5 runes, Tailwind v4 with the forked `design/tokens.css`, Hugeicons.
- Virtual list: own minimal component (fixed row height from `--row-h`, absolute rows, overscan 10). *Alternative:* a library. Rejected: fixed height makes it ~60 lines and avoids a dependency.
- State: one `inventory.svelte.ts` store holding a `Map<AppId, App>` plus a derived sorted and filtered array; batches mutate the map and bump one version signal.
- Window: `decorations: false`, transparent, `windowEffects: ["mica"]`; custom titlebar uses `data-tauri-drag-region`.
- Icons: a `get_icon(id)` command extracts with `SHGetFileInfoW` / `IShellItemImageFactory`, caches PNGs on disk, and is requested only for visible rows.

### 15. Desktop design token additions
Added to `design/tokens.css` and recorded in this repo's `DESIGN.md`:
- `--row-h`: 40px, 32px under `[data-density="compact"]`.
- `warn` and `protected` colours (light and dark).
- Content pane uses `rounded-tile` (16).
- `font-variant-numeric: tabular-nums` utility for numeric columns; if Urbanist lacks tabular figures, numbers use the system UI font.
Mobile rules that do not apply (photos first, bottom dock, flags) are dropped from the fork.

## Risks / Trade-offs

- [Raw `$MFT` parsing is the most complex code in the app (fixups, attribute lists, hard links)] -> build it first as a spike with a check against a folder walk of a test folder; `FSCTL_ENUM_USN_DATA` (names and parents, no sizes) is the simpler fallback for portable-exe discovery if parsing stalls.
- [Prefetch format is undocumented and changes between Windows versions] -> treat parse failure as "signal missing", never as an error; BAM covers most cases.
- [MFT read flagged by Defender or other security tools] -> runs only in the signed-by-user helper on a personal PC; on failure, fall back to the folder walk.
- [Leftover matching by name gives false positives] -> leftovers are listed only, never auto-deleted, and deletion goes to the Recycle Bin.
- [Uninstallers that ignore silent switches or reboot the PC] -> "needs your input" state, timeout, queue pauses; reboot-requiring exit codes (3010, 1641) are shown as "done, restart needed".
- [Registry watcher misses changes during sleep] -> rescan tier 1 on resume and on window show.
- [WebView2 cold start ~300 ms] -> tray residence; first window creation happens at login, hidden.
- [Protected list goes stale] -> user can unlock per app; list lives in one file for easy updates.

## Migration Plan

New app; nothing to migrate. Rollback = uninstall. Cache format carries a version number; on mismatch the cache is dropped and rebuilt by a full scan.

## Open Questions

- App name and icon (affects only branding, folder names and tray).
- Whether to start at login by default (a Settings toggle either way).
