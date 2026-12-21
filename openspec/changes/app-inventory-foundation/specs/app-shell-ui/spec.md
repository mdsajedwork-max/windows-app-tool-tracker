## Purpose

The desktop interface: a Files-app style layout on the Trip Point design tokens that stays smooth with thousands of rows and opens instantly from the tray.

## ADDED Requirements

### Requirement: Layout
The window SHALL have a custom titlebar (back, forward, refresh, search, activity, window controls), a left sidebar, a toolbar with breadcrumb and actions, the app list, an optional preview pane and a status bar.

The sidebar SHALL contain, in order: Views (All apps, Unused, Large, Recent, Dev tools) with counts; Sources with counts and a size bar each; Sync (placeholder until sync exists); Saved filters; Settings at the bottom.

#### Scenario: Selecting a source
- **WHEN** the user selects "Scoop" in Sources
- **THEN** the list shows only Scoop packages and the breadcrumb reads "Sources > Scoop"

### Requirement: Default landing view
The app SHALL open on All apps sorted by last used, least recent first, with "unknown" last-used placed after dated entries.

#### Scenario: Opening the app
- **WHEN** the app opens
- **THEN** All apps is selected and the least recently used apps are at the top

### Requirement: Smooth large list
The list SHALL render only visible rows, SHALL stay smooth while scrolling 5,000 rows, and SHALL update rows in place as scan results arrive without moving the user's scroll position or selection.

#### Scenario: Results arrive while scrolled
- **WHEN** new scan results arrive while the user is scrolled halfway down
- **THEN** the visible rows and the selection stay where they are

### Requirement: Columns, sort and search
The list SHALL show Name (with icon), Publisher, Version, Size, Last used (with confidence marker), Installed and Source; every column SHALL be sortable; search SHALL filter by name, publisher and source as the user types.

#### Scenario: Searching
- **WHEN** the user types "node" in search
- **THEN** only matching apps are shown, within 50 ms of the keystroke

### Requirement: View modes
The list SHALL offer details, compact and grid view modes.

#### Scenario: Switching to grid
- **WHEN** the user picks grid view
- **THEN** apps are shown as icon tiles with name and size

### Requirement: Row density
The list SHALL offer comfortable (40px rows, default) and compact (32px rows) density in Settings; buttons and the floating selection bar SHALL keep a 44px minimum target.

#### Scenario: Switching density
- **WHEN** the user picks compact
- **THEN** rows become 32px tall and the list keeps the current scroll item in view

### Requirement: Preview pane
Selecting one app SHALL show a preview pane with icon, name, publisher, version, size (measured or estimated), install folder, each last-used signal and the combined confidence, tag, protected status, leftovers after uninstall, and the Uninstall action.

#### Scenario: Toggle pane
- **WHEN** the user turns the preview pane off from the toolbar
- **THEN** the list takes the full width and the choice is remembered

### Requirement: Selection bar
When one or more apps are selected, a floating selection bar SHALL show the count, total size and the Uninstall and Tag actions.

#### Scenario: Multi-select
- **WHEN** the user selects 12 apps
- **THEN** the floating bar shows "12 selected", their total size, Uninstall and Tag

### Requirement: Activity flyout and status bar
The activity button SHALL show a dot while work is running and open a flyout with each scan tier's state, source errors and the uninstall queue. The status bar SHALL show app count, selection count and size, and deep-scan progress.

#### Scenario: Deep scan running
- **WHEN** the deep tier runs
- **THEN** the activity button shows a dot and the status bar shows its progress

### Requirement: Tray residence
Closing the window SHALL hide it to the tray; reopening from the tray SHALL show it with no visible loading; Quit SHALL be available from the tray menu.

#### Scenario: Reopen from tray
- **WHEN** the user clicks the tray icon after closing the window
- **THEN** the window appears with the current list immediately

### Requirement: Theme and design tokens
The UI SHALL use only design tokens (no raw colours or arbitrary sizes in components), SHALL support light, dark and system themes (system by default), SHALL use tabular numbers for sizes and dates, and SHALL turn glass surfaces solid when reduced transparency is requested.

#### Scenario: Reduced transparency
- **WHEN** Windows requests reduced transparency
- **THEN** the floating bar and other glass surfaces render solid

### Requirement: Keyboard and accessibility
Every action SHALL be reachable by keyboard (arrows to move, Space to select, Ctrl+A, Ctrl+F, Delete to uninstall the selection), focus SHALL be visible, and icon-only buttons SHALL have labels.

#### Scenario: Keyboard-only uninstall
- **WHEN** the user selects apps with Space and presses Delete
- **THEN** the uninstall confirmation opens
