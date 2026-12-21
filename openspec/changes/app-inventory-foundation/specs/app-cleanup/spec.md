## Purpose

Lets the user find forgotten apps and tools and remove them safely, one at a time or in bulk, without breaking the system.

## ADDED Requirements

### Requirement: Tags
The user SHALL be able to tag any app as keep, review or remove; tags SHALL persist across restarts and app updates.

#### Scenario: Tag survives update
- **WHEN** an app tagged "keep" is updated to a new version
- **THEN** it is still tagged "keep"

### Requirement: Protected apps
The system SHALL mark runtimes, drivers, system components and entries on a built-in protected list as protected, and SHALL not offer uninstall for them unless the user explicitly unlocks that one app.

#### Scenario: Selecting a runtime
- **WHEN** the user selects a Visual C++ runtime
- **THEN** it is shown as protected and the Uninstall action is disabled with the reason shown

#### Scenario: Unlocking one app
- **WHEN** the user unlocks a protected app and confirms
- **THEN** only that app becomes removable

### Requirement: Uninstall confirmation
The system SHALL show the list of apps, their total size and any protected or shared-dependency warnings, and SHALL wait for confirmation before removing anything.

#### Scenario: Bulk uninstall
- **WHEN** the user selects 12 apps and presses Uninstall
- **THEN** a confirmation lists all 12 with their total size
- **AND** nothing is removed until the user confirms

### Requirement: Serial uninstall queue
The system SHALL run uninstalls one at a time, preferring a silent uninstall when the app provides one, and SHALL show each item's state: waiting, running, needs your input, done, failed or skipped.

#### Scenario: Uninstaller opens its own window
- **WHEN** an uninstaller shows its own window instead of running silently
- **THEN** the item shows "needs your input" and the queue waits for it

#### Scenario: Uninstaller hangs
- **WHEN** an uninstaller runs longer than the timeout (default 10 minutes)
- **THEN** the item is marked failed with "timed out" and the queue continues

#### Scenario: Cancel the rest
- **WHEN** the user cancels the queue
- **THEN** the running item finishes and the remaining items are marked skipped

### Requirement: Uninstall result verified
The system SHALL mark an uninstall done only when the app's entry has disappeared from its source after the uninstaller exits.

#### Scenario: Uninstaller exits but app remains
- **WHEN** the uninstaller exits successfully but the app is still registered
- **THEN** the item is marked failed with "still installed"

### Requirement: Restore point before bulk removal
The system SHALL try to create a Windows restore point before running a queue of more than one machine-wide uninstall, and SHALL tell the user when it could not.

#### Scenario: System Restore disabled
- **WHEN** creating the restore point fails
- **THEN** the user is told and asked whether to continue without it

### Requirement: Uninstall log
The system SHALL record every uninstall attempt with app identity, name, version, time, command source and result, and SHALL keep this log across restarts.

#### Scenario: Reviewing past removals
- **WHEN** the user opens the uninstall history
- **THEN** every past attempt is listed with its result

### Requirement: Leftovers listed, never auto-deleted
After an uninstall, the system SHALL list folders left behind for that app with their sizes, and SHALL delete a leftover folder only when the user selects it and confirms; deleted folders SHALL go to the Recycle Bin.

#### Scenario: Leftover folder found
- **WHEN** an app's install or data folder still exists after uninstall
- **THEN** it is listed under Leftovers in the preview pane with its size

#### Scenario: Deleting a leftover
- **WHEN** the user selects a leftover folder and confirms
- **THEN** the folder is moved to the Recycle Bin

### Requirement: Remove dev-tool packages
The system SHALL remove package-manager packages (Scoop, Chocolatey, npm, pip, cargo, dotnet tools, VS Code extensions) through that package manager's own remove command, and SHALL show the item as failed when that package manager is not available.

#### Scenario: Removing a global npm package
- **WHEN** the user uninstalls a global npm package
- **THEN** npm's own uninstall is used and the package disappears from the list
