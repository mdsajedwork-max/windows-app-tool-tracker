## Context

`cleanup::is_protected` marks runtimes/drivers/system parts; `App.unlocked` lets the user override it. The plan, queue and installer recycle each check rules on their own. This PC is Entra-joined and Intune-enrolled; Intune records the MSIs it deployed under `HKLM\SOFTWARE\Microsoft\EnterpriseDesktopAppManagement\<SID>\MSI\{ProductCode}` (FortiClient VPN, Intune Management Extension, RustDesk here).

## Goals / Non-Goals

**Goals:** one backend check used by every removal path; company detection without admin rights; Basic as the default.

**Non-Goals:** reading Intune Win32 app (IME) detection rules, ConfigMgr deployments, MDM-pushed Store apps; policies that block settings other than removal.

## Decisions

- **D1 Company signals** (`engine/company.rs`, read at start and before every full scan, registry only):
  - managed device: `CloudDomainJoin\JoinInfo` exists, or an `Enrollments` entry has a ProviderID, or `USERDNSDOMAIN` is set (domain logon).
  - deployed product codes: EDAM MSI subkeys (all SIDs, braces stripped, lowercase) and Group Policy `AppMgmt\*\Product ID`.
  - org name: `CloudDomainJoin\TenantInfo\*\DisplayName`, else `USERDNSDOMAIN`.
  - agents: a fixed list of security and device-management product names, used only on a managed device. ponytail: a name list; add products as they show up.
- **D2 Flag.** `Flags.managed` is recomputed in `Engine::upsert` (like `protected`), so every scan path keeps it current.
- **D3 Mode.** Stored as cache meta `pro_mode`; `Engine::pro()`. Commands `get_policy` → `{pro, managed_device, org}` and `set_pro(on)`.
- **D4 One check.** `cleanup::block(engine, app) -> Option<reason>`: managed → company reason; protected and not (pro and unlocked) → protected reason. Used by `plan`, the queue and `set_unlocked` (refused when managed or not Pro).
- **D5 Installers.** After tagging, a file matched to a managed app, or named like an agent on a managed device, gets advice `company`. `recycle` re-tags the stored list and refuses `company` always and `system` unless Pro.
- **D6 UI.** `policy` store loaded at start. Sidebar footer: Basic/Pro switch (Pro asks to confirm) and "Managed by {org}" when managed. App list in Basic hides system/update/protected/managed regardless of "Show system components" (that setting applies in Pro). Company badge (building icon) in rows; Preview pane shows "Company-managed" text and no Unlock; Unlock only in Pro. Installers view in Basic hides System and Company rows; Company rows cannot be selected in Pro.

## Risks / Trade-offs

- A name-based agent match can lock an app the user installed themselves on a work PC → only on managed devices, and that is the safe side.
- Basic hides runtimes, so "Used by" links still show them in other apps' details; they just cannot be removed there.
