# installer-cleanup-advice Specification

## Purpose
Tell the user which installer files to keep and which are safe to remove, and let them remove the suggested ones in bulk.

## Requirements

### Requirement: Advice for every installer
Each installer SHALL carry exactly one advice with a short reason: Keep, Delete, Review or System. Files inside Windows, Program Files, ProgramData or any Package Cache folder (installer caches used to repair, update and uninstall) SHALL be System and SHALL never be suggested for deletion.

#### Scenario: Installer cache
- **WHEN** a file is in `C:\Windows\Installer` or `C:\ProgramData\Package Cache`
- **THEN** its advice is System with a reason saying Windows or the app uses it

### Requirement: Keep the newest setup of each product
Among the user's own installer files (outside the system folders above) for the same product, the one with the highest version SHALL NOT be suggested for deletion. Older versions SHALL be Delete, naming the newer version on disk. Extra copies of the same version SHALL be Delete, keeping one copy: the one in the user's own folders over an app's updater copy in AppData, else the most recently modified. Setups in temp folders SHALL be Delete and SHALL NOT count as the newest setup of a product.

#### Scenario: Several versions downloaded
- **WHEN** Downloads holds Figma Agent setups 126.7, 126.10 and 126.12
- **THEN** 126.12 is not Delete, and 126.7 and 126.10 are Delete with reason "Older than 126.12, also on disk"

#### Scenario: Same file twice
- **WHEN** `setup.exe` and `setup (1).exe` are the same product and version
- **THEN** the older copy is Delete as a duplicate and the newer copy is kept

#### Scenario: Newest copy only in a temp folder
- **WHEN** VLC 3.0.24 is only in a temp folder and VLC 3.0.23 is in Downloads
- **THEN** the temp copy is Delete and the 3.0.23 setup is not Delete

### Requirement: Advice for the newest setup
The newest setup of a product SHALL be Keep when its version is installed or newer than the installed one, and Review when the installed version is newer (outdated setup) or the product is not installed.

#### Scenario: Outdated setup
- **WHEN** the only VLC setup is 3.0.23 and VLC 3.0.24 is installed
- **THEN** it is Review with reason "Installed 3.0.24 is newer; this setup is outdated"

### Requirement: Cleanup helper and bulk delete
The Installers view SHALL show how many files are suggested for deletion and their total size, select all of them in one action, and filter the list to them. Moving files to the Recycle Bin SHALL always ask for confirmation, listing each file with its reason; the user can unselect files before confirming.

#### Scenario: One-click cleanup
- **WHEN** the user clicks Select suggested and then Recycle, and confirms
- **THEN** exactly the suggested files go to the Recycle Bin and leave the list, and the newest setup of each product stays
