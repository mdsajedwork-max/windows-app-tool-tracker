## Purpose

Adds the information only admin rights can give: real disk sizes, portable tools found anywhere on disk, leftover folders and reliable last-used dates, through a small helper that runs elevated only when needed.

## ADDED Requirements

### Requirement: Elevation on demand
The system SHALL run unelevated and SHALL start an elevated helper, with one UAC prompt, only when the user starts the deep tier or an action that needs admin rights. The helper SHALL stay available for the session and SHALL exit after 10 minutes idle.

#### Scenario: First deep action of a session
- **WHEN** the user starts the deep tier for the first time in a session
- **THEN** one UAC prompt is shown
- **AND** later admin actions in the same session show no further prompt while the helper is running

#### Scenario: Helper idle
- **WHEN** the helper has received no request for 10 minutes
- **THEN** it exits

### Requirement: Helper accepts only fixed commands
The helper SHALL accept only a fixed set of commands, SHALL NOT run command lines supplied by the UI, and SHALL accept connections only from the same user account that started it.

#### Scenario: Uninstall request
- **WHEN** the UI asks the helper to uninstall an app by identity
- **THEN** the helper reads that app's uninstall command from the registry itself and does not use any command text sent by the UI

#### Scenario: Connection from another user
- **WHEN** a process running as a different user connects to the helper
- **THEN** the connection is refused

### Requirement: UAC declined fallback
The system SHALL keep working with reduced depth when the user declines UAC.

#### Scenario: User declines
- **WHEN** the user declines the UAC prompt
- **THEN** sizes fall back to the installer's estimate and are marked "estimated"
- **AND** last-used falls back to unelevated signals with low confidence
- **AND** machine-wide apps offer "Open vendor uninstaller" instead of queued uninstall

### Requirement: File-index disk scan
The system SHALL read the NTFS file index of each local NTFS volume to measure real install-folder sizes, find executables outside known install sources (portable tools), and find leftover folders, and SHALL fall back to a folder walk on non-NTFS volumes.

#### Scenario: Real size replaces estimate
- **WHEN** the deep tier finishes for a volume
- **THEN** each app with an install folder on that volume shows its measured size instead of the estimate

#### Scenario: Portable tool found
- **WHEN** an executable exists outside every known install folder and outside Windows system folders
- **THEN** it is listed under the Portable source with its folder and size

#### Scenario: Non-NTFS drive
- **WHEN** a volume is not NTFS
- **THEN** it is scanned by walking folders and the scan still completes

### Requirement: Deep tier stays in the background
The deep tier SHALL run at low priority, SHALL not freeze the UI, and SHALL show progress in the status bar.

#### Scenario: Browsing during deep scan
- **WHEN** the deep tier is running
- **THEN** the list scrolls smoothly and the status bar shows deep-scan progress

### Requirement: Last-used with confidence
The system SHALL combine the available last-used signals (UserAssist, BAM, Prefetch) into one last-used date per app and SHALL show a confidence level: high when an execution-level signal exists, low when only launch-history signals exist, unknown when none exist.

#### Scenario: Command-line tool never launched from Start
- **WHEN** a tool has no last-used signal of any kind
- **THEN** its last-used is shown as "unknown", not as "never used"

#### Scenario: Signals disagree
- **WHEN** two signals report different last-used dates
- **THEN** the most recent date is shown
