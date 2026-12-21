## 1. Static detection

- [x] 1.1 `engine/needs.rs` PE import reader (machine + imported DLL names, bounds-checked); verify a test on this test binary's own exe (x64, the same DLL list `dumpbin /imports` shows, no VC++ runtime) and on a truncated buffer (no panic, no imports)
- [x] 1.2 `App.needs` plus the post-scan pass: VC++ with the app-local check, .NET runtimeconfig, WebView2 loader; logs its duration; verify on this PC that LittleBigMouse gets a `dotnet:` key, OneDrive or Office gets `webview2`, an MSVC-built app such as Blender gets `vc-x64` (Git is a MinGW build and needs none), and the pass takes under 1 s

## 2. Links

- [x] 2.1 `edges()` resolves `needs` to installed runtime apps, plus installer provider names and `VS.{…}` dependents; verify unit tests for key resolution and the VC++/VS record mapping
- [x] 2.2 Known-integration table (Git ← GitHub CLI, VS Code, GitPython, git_python, TortoiseGit, Sourcetree; WSL ← Docker Desktop); verify a unit test that Git's used-by holds GitHub CLI and gitpython

## 3. Recorder

- [x] 3.1 250 ms poll with 2 s running-time and last-used accounting; verify existing recorder tests pass and the measured CPU of the recorder thread is under 1% over 60 s
- [x] 3.2 `node.exe` command-line attribution to npm packages (`Wdk_System_Threading`); verify a unit test of argument-to-package matching, and live that a node script under an npm package folder starting `git` shows that package in Git's "Started by"

## 4. Ship

- [x] 4.1 Release build, install the NSIS setup, and verify in the installed app that Git, the VC++ x64 redistributable and the WebView2 Runtime each show a non-empty "Used by"
