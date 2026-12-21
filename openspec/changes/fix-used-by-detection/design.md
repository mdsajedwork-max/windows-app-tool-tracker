## Context

See proposal.md, Why. `links::edges()` builds every link on demand: in `get_usage` every 10 s, and in the uninstall plan. It must therefore stay cheap: no file I/O beyond what is cached. Scans run in tiers 1–3, then `usage::apply_unelevated`. Apps re-emitted by a scan start fresh, apart from fields that later passes fill in. The recorder is one thread that polls a ToolHelp snapshot.

## Goals / Non-Goals

**Goals**
- Correct "Used by" for runtimes and dev tools, without admin.
- No cost on the 10 s preview refresh.

**Non-Goals**
- Delay-load imports.
- pip console-script attribution.
- DLL-load tracing (ETW or Prefetch strings need admin).

## Decisions

**D1. `App.needs: Vec<String>` of runtime keys, filled by a post-scan pass (`engine/needs.rs`), resolved in `edges()`.**
- Keys: `vc-x64`, `vc-x86`, `vc-arm64`, `webview2`, and `dotnet:<framework>:<major>`.
- The pass runs after the tiers, next to `apply_unelevated`. It is persisted with the app, so `edges()` only maps keys to installed runtime apps by name (a few hundred string checks).
- *Alternative*: compute in `edges()` directly. Rejected: it would read files every 10 s.

**D2. Minimal PE import reader.** It reads:
- the DOS/PE headers (machine, optional-header magic, import directory) and the section table;
- then only the section that holds the import directory, capped at 32 MB.

Every offset is bounds-checked; a malformed file yields no imports.
- It scans the app's known exes plus up to 8 top-level `.exe` files in its install folder.
- *Alternative*: the `goblin`/`object` crates. Rejected: a new dependency for about 60 lines.

**D3. App-local runtime check.** If `vcruntime140.dll` or `msvcp140.dll` sits next to the exe, the app is not linked (app-local deployment).

**D4. .NET** from `*.runtimeconfig.json` in the install folder, one level deep:
- `framework` / `frameworks[]` name and major version;
- `includedFrameworks` (self-contained) is skipped.

Runtime apps are matched by name and major version, e.g. `Microsoft.NETCore.App` 8 → "Microsoft .NET Runtime - 8.x" and `Microsoft.WindowsDesktop.App` → "Windows Desktop Runtime".

**D5. WebView2** is detected when `WebView2Loader.dll` exists up to 3 levels under the install folder. Office (root\Office16) and OneDrive (version folder) are why the depth is 3. jwalk is already a dependency.

**D6. Installer records.**
- Provider with no product code: if its name matches `VC.Redist.<arch>` or `VC,redist.<arch>`, resolve it to the top-level VC++ redistributable of that architecture.
- Dependent `VS.{…}`: map to every installed "Visual Studio …" product, excluding Code and the Installer.
- *ponytail*: this links to all VS instances when there are several. Upgrade path: read `state.json` per instance.

**D7. Known integrations: a small static table** of (consumer name prefix → tool name prefix, reason) in `links.rs`, with a `ponytail:` note:
- a hand-kept list that grows as needed;
- recorded launches fill the long tail.

**D8. 250 ms poll.**
- New pids are queried as now.
- Running-time accounting and the 5-minute last-used marking run every 8th tick, so `running(…, 2 s)` is unchanged.
- *Measured during apply*:
  - a ToolHelp snapshot costs 8.7 ms with about 350 processes, so polling it 4 times a second used 4.4% of a core;
  - each poll now calls `EnumProcesses` (0.05 ms) and takes the snapshot only when a pid is new;
  - the whole app idles at 0.63% of one core.

**D9. Script attribution for `node.exe` only.**
- Read the process command line with `NtQueryInformationProcess(ProcessCommandLineInformation)`, which works on the user's own processes without admin.
- Take each path-like argument and map it with `Matcher::path`. A match on an npm package (its install folder is the package folder) becomes the process's app. The exe's app (Node.js) is kept as `host` and marked used.
- Classification is unchanged and uses the effective app, so a package started from a terminal is direct, and the package's own node children are skipped.

## Risks / Trade-offs

- **[PE parse on huge or odd files]** → headers are read first; the import section is capped; any error gives no imports.
- **[WebView2 walk in very large folders]** → depth is 3 and it runs once per scan in the background. Time is measured and logged; if it is over 1 s, it moves to the mtime-stamp cache used by other scanners.
- **[False "known integration" links when the consumer does not really use the tool]** → the reason says "uses Git for source control", not "requires". The table is limited to real hard requirements or primary features.
- **[250 ms still misses sub-250 ms calls]** → a link needs only one sighting; frequent callers such as editors are caught within minutes.

## Migration Plan

- `App.needs` is `#[serde(default)]`, so old caches load and the field fills on the next scan, which runs on start.
- Rollback: the previous installer.
