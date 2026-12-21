# installer-files Specification

## Purpose
List every installer file on the PC and tag each one by whether what it installs is already installed, so old setups can be found, kept for reinstalling, or cleaned up.

## Requirements

### Requirement: Find installer files on all fixed drives
The system SHALL search every fixed drive for installer files without needing administrator rights: Windows Installer packages (.msi), app packages (.msix, .msixbundle, .appx, .appxbundle) and setup programs (.exe). Installer caches kept by Windows and apps (the Windows Installer cache, Package Cache) SHALL be included. Windows system folders other than the Windows Installer cache, the Recycle Bin and dependency folders (node_modules, .git) SHALL be skipped. Uninstallers and patch files SHALL NOT be listed.

#### Scenario: Downloaded setup is listed
- **WHEN** `Downloads\Git-2.47.1-64-bit.exe` (an Inno Setup installer) exists
- **THEN** it appears in the Installers view with name "Git" and version 2.47.1

#### Scenario: Regular program is not listed
- **WHEN** a folder holds `notepad++.exe` (not an installer) and `uninstall.exe`
- **THEN** neither file appears

#### Scenario: Cached MSI is listed
- **WHEN** `C:\Windows\Installer` holds a cached .msi for an installed product
- **THEN** it appears with that product's name and version

### Requirement: Read what each installer installs
For each installer the system SHALL show product name, version and publisher when the file states them (MSI properties, the program's version information, the package name), falling back to the file name. Size, modified date and full path SHALL always be shown.

#### Scenario: No metadata
- **WHEN** a setup .exe has no version information
- **THEN** its name and version are taken from the file name (`tool-setup-1.2.3.exe` → "tool", 1.2.3)

### Requirement: Tag installers against installed apps
Each installer SHALL carry exactly one tag computed from the current inventory: **Installed** when the same product is installed in the same version (or the installer states no version), **Other version installed** when the product is installed in a different version, showing that version, and **Not installed** otherwise. An MSI whose product code is installed SHALL be tagged Installed. Tags SHALL follow installs and uninstalls without rescanning the drives.

#### Scenario: Same version
- **WHEN** the installer is "7-Zip 24.08" and "7-Zip 24.08 (x64)" is installed
- **THEN** it is tagged Installed

#### Scenario: Other version
- **WHEN** the installer is "Node.js 20.11.0" and Node.js 22.12.0 is installed
- **THEN** it is tagged Other version installed and shows 22.12.0

#### Scenario: Uninstalled later
- **WHEN** an installed app is uninstalled
- **THEN** its installers switch to Not installed the next time the view is shown

### Requirement: Installers view
The app SHALL have an Installers entry in the sidebar with the number of installer files. The view SHALL list installers with tag, name, version, publisher, size, date and location; filter by tag with counts; search by name or path; sort by any column; show a file in Explorer; and move selected files to the Recycle Bin after confirmation. The last results SHALL show immediately when the view opens while a background rescan runs, with a visible scanning state.

#### Scenario: Open the view
- **WHEN** the user opens Installers after an earlier scan
- **THEN** the last list shows at once and updates when the rescan finishes

#### Scenario: Remove old setups
- **WHEN** the user selects Not installed and Other version installers and confirms Move to Recycle Bin
- **THEN** the files go to the Recycle Bin and leave the list
