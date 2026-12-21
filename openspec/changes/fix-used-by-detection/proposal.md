## Why

"Used by" works for Node.js only. On this PC, 449 links exist, and every one comes from package managers (npm 9, pip 262), Store frameworks (176) or 2 observed launches. Desktop programs that need Git, the VC++ runtime, .NET or WebView2 get nothing, so the app reports "No other app is known to need it" for tools that are in fact needed. That is the exact mistake the feature is meant to prevent. Four causes were found:

1. **No static evidence for desktop apps.** Links come only from package managers, Store manifests and installer records. Nothing looks at what a desktop program actually loads: VC++ DLL imports, a .NET `runtimeconfig.json`, or a bundled WebView2 loader.
2. **Installer records are mostly dropped.** 107 providers have dependents, but:
   - every dependent is a bundle GUID (the app's own parent, skipped) or `VS.{GUID}` (Visual Studio, never matched);
   - providers such as `Microsoft.VC.Redist.x64,v14.20` have no product code, so they never resolve.
3. **2 s polling misses tool calls.** Editors and CLIs run `git` for tens of milliseconds. A 7 s test call was seen; real calls almost never are.
4. **Script tools are credited to their interpreter.** `node.exe …\node_modules\@anthropic-ai\claude-code\cli.js` starting git is recorded as "Node.js started it". The npm package that really uses git is invisible.

## What Changes

- Detect runtime requirements from each desktop app's files after every scan, and link the app to the installed runtime:
  - **VC++ runtime**: the app's exes import `vcruntime140`/`msvcp140` and the DLL is not shipped next to them.
  - **.NET**: from the `runtimeconfig.json` framework name and major version.
  - **WebView2**: a `WebView2Loader.dll` is in the app folder.
- Read installer dependency records fully:
  - resolve VC++ provider names that have no product code;
  - map `VS.{…}` dependents to the installed Visual Studio products.
- Add a short table of well-known tool integrations, for example GitHub CLI, VS Code and GitPython use Git, and Docker Desktop uses WSL. These are shown with their reason.
- Watch processes every 250 ms instead of 2 s, so short tool calls are seen. Running time is still added up every 2 s.
- Credit a `node.exe` process that runs an npm package's script to that package: its launches, its "Started by" entries and its last-used date. Node.js is also marked used.

## Capabilities

### New Capabilities
- `app-dependency-detection`: finding which installed apps need which others, from app files, installer records, known integrations and observed launches, including short-lived and script-hosted ones.

### Modified Capabilities
<!-- None: `app-usage` is still an in-flight change (app-usage-insights) with no main spec yet. -->

## Impact

- **New**: `src-tauri/src/engine/needs.rs` (PE import reader, .NET and WebView2 detection).
- **Changed**:
  - `engine/mod.rs`: `App.needs` field; the detection runs after the scan tiers.
  - `engine/links.rs`: resolve needs, installer provider names and VS dependents, known integrations.
  - `engine/recorder.rs`: 250 ms poll; command-line attribution for `node.exe`.
- **Dependency**: windows crate feature `Wdk_System_Threading`, for `NtQueryInformationProcess`.
- **Out of scope**: pip console-script attribution; delay-loaded imports; anything that needs admin.
