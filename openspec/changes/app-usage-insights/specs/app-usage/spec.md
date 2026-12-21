## ADDED Requirements

### Requirement: Usage recording
While running, the app SHALL record every launch of an inventory app's executable, classified as direct or indirect, and the app's running time per day. Launches by another process of the same app (helper and renderer processes) SHALL NOT count. Records SHALL be kept per day for at least 365 days and survive restarts.

#### Scenario: Direct launch from Start
- **WHEN** the user opens an app from Start, Explorer, the taskbar or a terminal while Toolshed runs
- **THEN** that day's direct launch count for the app increases by one

#### Scenario: Indirect launch by another app
- **WHEN** VS Code starts `node.exe`
- **THEN** Node.js gets one indirect launch and VS Code is recorded as its launcher

#### Scenario: Child processes of the same app
- **WHEN** a browser starts 20 helper processes of its own exe
- **THEN** no extra launches are counted

### Requirement: Start with Windows
The app SHALL register itself to start hidden at sign-in, on by default, with a setting to turn it off. Turning it off SHALL remove the registration and stay off.

#### Scenario: Setting turned off
- **WHEN** the user turns off "Start with Windows"
- **THEN** the sign-in entry is removed and is not re-added on later starts

### Requirement: Windows usage history
The app SHALL read Windows' own usage history when available: UserAssist launch count and focus time as direct use (no admin), and Prefetch run count and last run times as total runs (elevated helper). Each figure SHALL be shown with its source.

#### Scenario: Never recorded but used before
- **WHEN** an app was used before Toolshed was installed
- **THEN** the preview shows the Windows launch count and focus time, labelled as Windows data

### Requirement: Use rate
The app SHALL show a use rate in runs per week from the best available basis, in order: Toolshed records (7 or more days), Prefetch run times (2 or more), Windows launch count since install. The basis SHALL be shown; with no basis the rate SHALL read "not enough data".

#### Scenario: Fresh install of Toolshed
- **WHEN** fewer than 7 days are recorded and Prefetch has 8 run times over 4 weeks
- **THEN** the rate is about 2 per week, "from Windows Prefetch"

### Requirement: Direct and indirect use shown separately
The preview SHALL show direct and indirect launches separately for the last 7 and 30 days, a 12-week history, running time, and the apps that launched it with counts.

#### Scenario: Dev tool used only through an editor
- **WHEN** Node.js was never opened directly but VS Code started it 40 times this week
- **THEN** direct shows 0, indirect shows 40, and "VS Code" is listed as a launcher

### Requirement: Dependency links
The app SHALL show which inventory apps use the selected app and which it uses, from: package-manager packages and their host tool (npm to Node.js, pip to its Python, cargo to Rust, dotnet tools to the .NET SDK, Go, VS Code extensions to VS Code), MSI dependency registrations, Store package framework dependencies, and recorded launchers. Each link SHALL show its reason.

#### Scenario: Node.js with global npm packages
- **WHEN** the user selects Node.js and 12 global npm packages are installed
- **THEN** "Used by" lists those packages as "npm package" links

#### Scenario: Store framework
- **WHEN** the user selects a VCLibs framework package
- **THEN** "Used by" lists the Store apps that declare it as a dependency

### Requirement: Uninstall warning for used apps
The uninstall confirmation SHALL warn for each queued app that other inventory apps use, naming up to three of them and the total count.

#### Scenario: Removing Node.js
- **WHEN** the user queues Node.js for uninstall and VS Code launched it
- **THEN** the confirmation shows "Used by Visual Studio Code" (and the npm packages) as a warning before anything runs
