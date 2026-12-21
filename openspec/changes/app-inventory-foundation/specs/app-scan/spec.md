## Purpose

Builds and keeps current a complete inventory of everything installed on the PC, across every install source, fast enough that the list never feels like it is loading.

## ADDED Requirements

### Requirement: Cached inventory shown first
The system SHALL show the inventory saved from the previous scan as soon as the window appears, before any new scan result arrives, and SHALL mark it as refreshing until the fast tiers finish.

#### Scenario: Reopen after a previous scan
- **WHEN** the user opens the app and a saved inventory exists
- **THEN** the saved list is shown without waiting for any scanner
- **AND** a refreshing indicator is shown until tiers 1-3 complete

#### Scenario: First run with no saved inventory
- **WHEN** the user opens the app for the first time
- **THEN** skeleton rows are shown until the first tier streams results

### Requirement: Tiered streaming scan
The system SHALL scan in tiers ordered by cost and SHALL stream each tier's results into the list as they are found, without blocking the UI.

| Tier | Sources | Target (warm SSD) |
|---|---|---|
| 1 | Registry uninstall entries (machine 64-bit, machine 32-bit, current user) | under 300 ms |
| 2 | Store/AppX packages, Start menu shortcuts, WSL distros | under 1 s |
| 3 | Scoop, Chocolatey, npm global, pip, cargo, dotnet tools, Go binaries, VS Code extensions | under 3 s |
| 4 | Deep tier (see `deep-scan`) | background |

#### Scenario: Results appear progressively
- **WHEN** a scan runs
- **THEN** rows from tier 1 appear before tier 2 finishes
- **AND** the UI keeps scrolling and responding to input during every tier

#### Scenario: Tier timings recorded
- **WHEN** a tier finishes
- **THEN** its duration and item count are written to the log

### Requirement: Package managers read without running their tools
The system SHALL discover tier 3 packages by reading the package managers' own files on disk and SHALL NOT launch their command-line tools during a scan.

#### Scenario: npm not on PATH
- **WHEN** npm's global folder exists but npm is not on PATH
- **THEN** global npm packages are still listed

#### Scenario: Package manager not installed
- **WHEN** a package manager has no files on disk
- **THEN** that source is skipped without an error shown to the user

### Requirement: Native identity and app tree
The system SHALL identify each entry by its source's native identifier (MSI product code or registry key name, AppX package family, package-manager package name) and SHALL group related entries as a parent with children rather than merging them.

#### Scenario: Two versions installed side by side
- **WHEN** Python 3.11 and Python 3.12 are both installed
- **THEN** they are listed as two separate apps

#### Scenario: Bundle with child packages
- **WHEN** a bundle installer registered hidden child packages
- **THEN** the bundle is one row and its children are shown only when the row is expanded

#### Scenario: Identity survives an update
- **WHEN** an app updates and its display name changes version number
- **THEN** it keeps the same identity, tags and history

### Requirement: Noise hidden by default
The system SHALL hide updates, hotfixes, and entries marked as system components by default, and SHALL let the user show them with a filter.

#### Scenario: Hotfix entries
- **WHEN** the registry contains update or hotfix entries
- **THEN** they are not shown in All apps unless "Show system and updates" is on

### Requirement: Live updates without rescanning
The system SHALL watch install sources for changes while running and SHALL update only the affected rows when something is installed, changed or removed.

#### Scenario: App installed while the app is open
- **WHEN** the user installs a program while the app is running
- **THEN** it appears in the list within 5 seconds without a manual rescan

#### Scenario: Unchanged sources skipped
- **WHEN** a rescan runs and a source has not changed since the last scan
- **THEN** that source is not re-read

### Requirement: Scan failures are isolated
The system SHALL continue scanning when one entry or one source fails, and SHALL report the failure for that source only.

#### Scenario: Corrupt registry entry
- **WHEN** one registry uninstall entry cannot be read
- **THEN** all other entries are still listed
- **AND** the failure is recorded in the activity flyout for that source

### Requirement: Cancellable scans
The system SHALL stop a running scan within 200 ms when the user starts a new scan or quits.

#### Scenario: Rescan during deep tier
- **WHEN** the user presses Rescan while the deep tier runs
- **THEN** the running scan stops and a new scan starts
