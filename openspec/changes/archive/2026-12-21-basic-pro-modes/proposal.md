## Why

Toolshed shows everything on the PC, including runtimes, system parts and installer caches, so it is easy to remove something that breaks Windows or other apps. On a work PC some apps are required by the company (deployed through Intune or Group Policy, security agents), and removing them breaks policy no matter how experienced the user is.

## What Changes

- **Basic mode** (default): only items that are safe to remove are shown and can be removed. System components, updates, protected runtimes/drivers and installer caches are hidden; unlocking protected apps is not offered.
- **Pro mode**: everything is shown; protected apps can be unlocked and installer caches recycled, with warnings. Switching to Pro asks for confirmation.
- **Company lock** (both modes): apps the organization deployed or enforces are marked Company-managed and can never be uninstalled, unlocked or have their installer files recycled. Enforced in the backend, not only the UI.
- The mode is stored by the backend and checked on every uninstall, unlock and recycle.

## Capabilities

### New Capabilities
- `safety-modes`: Basic/Pro modes and the company-managed lock.

### Modified Capabilities
<!-- none: earlier capabilities are still in unarchived changes; this change layers on them -->

## Impact

- Rust: new `engine/company.rs` (management signals), `Flags.managed`, mode in the cache meta, checks in `cleanup.rs` (plan, queue, unlock) and `installers.rs` (advice, recycle); commands `get_policy`, `set_pro`.
- UI: mode switch in the sidebar, Basic filtering in the app list and Installers view, Company badge and lock text, unlock only in Pro.
