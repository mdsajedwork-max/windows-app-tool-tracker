## Purpose

Find garbage that software leaves on the PC, say how safe each item is to remove, and remove what the user picks.

## ADDED Requirements

### Requirement: Junk scan
The Cleaner SHALL find: folders directly under Program Files, Program Files (x86), ProgramData, AppData\Local, AppData\Local\Programs and AppData\Roaming that no installed app uses or matches by name or publisher (left behind); entries in the user's temp folder untouched for 7 days; crash dumps and Windows error reports; npm, pip, Yarn and NuGet download caches. Each item SHALL show its size, file count, last change and location.

#### Scenario: Leftover of an uninstalled app
- **WHEN** `AppData\Roaming\OldTool` exists and no installed app is named or published as OldTool
- **THEN** it is listed under "Left behind by uninstalled software"

#### Scenario: Folder of an installed app
- **WHEN** `AppData\Local\Android` exists and Android Studio is installed
- **THEN** it is not listed

### Requirement: Safety rating
Each item SHALL be rated Safe, Review or Company, with a reason. A left-behind folder SHALL be Review when it is machine-wide, contains programs (.exe, .dll, .sys, .msi), contains documents or saves, changed in the last 30 days, or is larger than 1 GB; otherwise Safe. Temp, crash dump and cache groups SHALL be Safe. Folders named like a security or management agent on a company-managed PC SHALL be Company. After a scan, Safe items SHALL be selected and Review items SHALL NOT.

#### Scenario: Leftover with programs
- **WHEN** a left-behind folder contains `tool.exe`
- **THEN** it is Review with the reason "Contains programs"

### Requirement: Cleaning
Cleaning SHALL move items to the Recycle Bin after a confirmation that lists them and warns about Review items. Only items from the last scan SHALL be accepted. Company items SHALL be refused in every mode; machine-wide items SHALL be refused in Basic mode. Files in use SHALL be skipped and reported.

#### Scenario: Temp file in use
- **WHEN** a temp file is locked by a running program
- **THEN** the rest of the temp group is cleaned and the result says one file was skipped

#### Scenario: Basic refuses machine-wide
- **WHEN** the mode is Basic and a request names a folder under Program Files
- **THEN** it is refused
