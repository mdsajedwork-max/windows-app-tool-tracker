## Purpose

Carry the user's app list to another Windows install as a file and reinstall it there after a preview and the user's permission.

## ADDED Requirements

### Requirement: Export
The app SHALL export the user's top-level apps to a JSON file (`format: "toolshed"`, `version: 1`) with name, publisher, version and an install method: winget ID and source, package manager and package name, or manual. System components, updates, protected runtimes, company-managed apps, Toolshed itself, pip libraries without a command, and Store apps winget cannot install SHALL be left out. The file SHALL be shown in Explorer after export.

#### Scenario: winget app
- **WHEN** Git is installed and `winget list` shows it as `Git.Git` from winget
- **THEN** the export has Git with method winget, id `Git.Git`

#### Scenario: npm package
- **WHEN** the global npm package `@fission-ai/openspec` is installed
- **THEN** the export has it with method npm, name `@fission-ai/openspec`

### Requirement: Import preview
Importing a file SHALL show every entry with a status: Installed (already on this PC), Ready (installs automatically), Setup (a matching setup file was found on this PC) or Manual. Ready entries SHALL be selected; Setup entries SHALL start unticked because they open their own windows. Nothing SHALL run before the user confirms. Files of another format or version, and entries with unsafe IDs or names, SHALL be rejected or shown as Manual.

#### Scenario: Already installed
- **WHEN** the file lists 7-Zip and 7-Zip is installed here
- **THEN** it shows Installed and is not selected

### Requirement: Restore with permission
Starting a restore SHALL first show a permission dialog naming how many apps install from which sources and that installers may ask for admin rights. After confirmation the app SHALL install the chosen entries one at a time, winget first, then package managers, then setup files, showing each one's state (waiting, installing, needs input, done, failed with reason) and allowing Cancel of the rest. A package manager that is not available SHALL fail that entry with a reason. After the queue the app SHALL rescan.

#### Scenario: Package after its runtime
- **WHEN** Node.js (winget) and an npm package are both chosen
- **THEN** Node.js installs first and the npm package then finds npm

#### Scenario: Cancel
- **WHEN** the user cancels during the third of five installs
- **THEN** the third finishes and the last two show "cancelled"
