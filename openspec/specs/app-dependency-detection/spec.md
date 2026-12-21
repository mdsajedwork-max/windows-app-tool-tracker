# app-dependency-detection Specification

## Purpose
Find which installed apps need which other apps, so a tool that something else depends on is never shown as unneeded and never removed without a warning.

## Requirements

### Requirement: Runtime requirements from app files
After every scan, the system SHALL inspect each desktop app's installed files and link the app to the runtime it needs:
- **Visual C++ 2015–2022 runtime**: an app exe imports the runtime DLLs and does not ship them beside itself. The link goes to the redistributable of the same architecture.
- **.NET runtime**: the app declares a shared .NET framework. The link goes to the installed runtime of that kind and major version.
- **WebView2 runtime**: the app ships the WebView2 loader.

Each link SHALL say why it exists. Apps that ship their own copy of a runtime SHALL NOT be linked to it.

#### Scenario: Desktop app needs the VC++ runtime
- **WHEN** an app's 64-bit exe imports `vcruntime140.dll`, that DLL is not in the exe's folder, and the x64 VC++ redistributable is installed
- **THEN** the redistributable's "Used by" lists the app with a reason naming the Visual C++ runtime

#### Scenario: App ships its own runtime
- **WHEN** an app's exe imports `vcruntime140.dll` and the DLL is in the same folder
- **THEN** no link to the VC++ redistributable is made for that app

#### Scenario: .NET app
- **WHEN** an app folder holds a runtime configuration naming `Microsoft.WindowsDesktop.App` version 8, and Windows Desktop Runtime 8 is installed
- **THEN** that runtime's "Used by" lists the app

#### Scenario: WebView2 app
- **WHEN** an app folder contains `WebView2Loader.dll`
- **THEN** the WebView2 Runtime's "Used by" lists the app

### Requirement: Complete installer dependency records
The system SHALL resolve every Windows Installer dependency record whose provider and dependent map to inventory apps:
- providers registered under a name instead of a product code;
- dependents registered by the Visual Studio installer.

#### Scenario: Visual Studio needs the VC++ redistributable
- **WHEN** the VC++ x64 provider lists a `VS.{…}` dependent and Visual Studio Build Tools is installed
- **THEN** the VC++ x64 redistributable's "Used by" lists Visual Studio Build Tools with "lists it as a requirement"

### Requirement: Known tool integrations
The system SHALL link well-known consumers to the tools they call when both are installed, with a reason saying what the consumer uses the tool for. At least these pairs are covered:
- GitHub CLI, VS Code and GitPython use Git;
- Docker Desktop uses WSL.

#### Scenario: Git with GitHub CLI and GitPython installed
- **WHEN** Git, GitHub CLI and the `gitpython` pip package are installed
- **THEN** Git's "Used by" lists GitHub CLI and gitpython, and uninstalling Git warns about them

### Requirement: Short-lived tool calls are observed
While Toolshed runs, the system SHALL notice process starts at least every 250 ms, so tool calls lasting a fraction of a second are counted as launches with their launcher. Running time SHALL still be counted accurately. The added CPU use SHALL stay under 1% of one core on a typical PC.

#### Scenario: Editor runs git briefly
- **WHEN** another app starts `git.exe` and it runs for 0.5 s
- **THEN** Git gets one indirect launch, and that app appears in Git's "Started by" and "Used by"

### Requirement: Script tools credited to their package
When `node.exe` runs a script that belongs to an installed npm package:
- the process SHALL count as that package: its launches, its running time, and the "Started by" entry of anything it starts;
- Node.js SHALL also be marked as used.

#### Scenario: Claude Code runs git
- **WHEN** `node.exe` running `…\node_modules\@anthropic-ai\claude-code\cli.js` starts `git.exe`
- **THEN** Git's "Started by" and "Used by" list @anthropic-ai/claude-code, not Node.js

#### Scenario: npm CLI typed in a terminal
- **WHEN** the user types `openspec` in PowerShell
- **THEN** the openspec package gets a direct launch and Node.js's last-used date is updated
