# safety-modes Specification

## Purpose
Keep everyday cleanup safe (Basic), give experienced users full control (Pro), and never let either mode remove what the user's organization requires on the PC.

## Requirements

### Requirement: Basic and Pro modes
The app SHALL have two modes, Basic (default) and Pro, chosen in the sidebar and remembered across restarts. Switching to Pro SHALL ask for confirmation. The current mode SHALL be visible at all times.

#### Scenario: First start
- **WHEN** Toolshed starts for the first time
- **THEN** it is in Basic mode

### Requirement: Basic shows only safe items
In Basic mode the app list SHALL hide system components, updates, protected runtimes, drivers and system parts, and company-managed apps; the Installers view SHALL hide installer caches (System advice) and company-managed installer files. Unlocking protected apps SHALL NOT be offered, and the backend SHALL refuse to uninstall a protected app or recycle an installer cache in Basic mode even if it was unlocked earlier.

#### Scenario: Runtime hidden
- **WHEN** the mode is Basic
- **THEN** "Microsoft Visual C++ 2015-2022 Redistributable" is not listed and cannot be uninstalled

#### Scenario: Earlier unlock ignored
- **WHEN** a protected app was unlocked in Pro and the user switches back to Basic
- **THEN** an uninstall request for it is blocked as protected

### Requirement: Pro shows everything
In Pro mode all items SHALL be listed; protected apps can be unlocked and then uninstalled, and installer caches can be recycled after a warning. Company-managed items stay locked.

#### Scenario: Unlock in Pro
- **WHEN** the mode is Pro and the user unlocks a protected runtime
- **THEN** it can be uninstalled

### Requirement: Company-managed items are always locked
An app SHALL be company-managed when the organization deployed it (an MSI assigned through MDM/Intune or Group Policy software installation), or when the PC is managed by an organization (Entra/domain joined or MDM enrolled) and the app is a known security or device-management agent. Company-managed apps SHALL show a Company badge with the organization name when known, and SHALL NOT be uninstalled, unlocked, or have their installer files recycled in any mode; the backend SHALL refuse such requests.

#### Scenario: Intune-deployed app
- **WHEN** FortiClient VPN was assigned through Intune
- **THEN** it shows Company-managed and its Uninstall is unavailable in Basic and Pro

#### Scenario: Agent on a managed PC
- **WHEN** the PC is Entra-joined and CrowdStrike is installed
- **THEN** CrowdStrike is company-managed

#### Scenario: Personal PC
- **WHEN** the PC is not managed by an organization
- **THEN** no app is company-managed because of its name alone
