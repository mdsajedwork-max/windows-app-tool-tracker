## Context

`installers::tag()` already runs on every `installers` call with the live inventory and sets status, matched app and versions. Advice depends on the whole list (grouping), so it is computed right after tagging, in the same pass.

## Goals / Non-Goals

**Goals:** deterministic, explainable advice; never suggest removing files Windows or apps rely on.

**Non-Goals:** hashing files to prove duplicates, automatic deletion, permanent deletion (Recycle Bin only).

## Decisions

- **D1 System files.** Temp folder (`\appdata\local\temp\`) → Delete before grouping, so a temp copy never counts as the newest. Path under `\windows\`, `\program files`, `\programdata\` or `\package cache\` (Python's per-user cache lives in AppData) → System ("Used by Windows or the app to repair, update or uninstall"). These are left out of grouping.
- **D2 Groups.** Key = matched app id, else `base(name)` (fallback: the path, so unknown names stay alone). Sorted by version numbers (missing version lowest), then the user's own copy before an app's updater copy in AppData, then modified time, newest first.
- **D3 Rules.** Not first in group: same version as the first → Delete "Duplicate: another copy of this version is kept"; else Delete "Older than {v}, also on disk". First in group: installed → Keep "Setup of the installed version"; other and installed newer → Review "Installed {v} is newer; this setup is outdated"; other and setup newer → Keep "Newer than installed {v}: use it to update"; not installed → Review "Not installed: keep only if you still need it".
- **D4 Fields.** `advice` (keep | delete | review | system) and `reason` on `Installer`, filled by `tag()`; no storage change.
- **D5 UI.** A banner over the list: "{n} older or duplicate setups can go · {size}" with **Select suggested** and **Show only these**. Advice badge and reason in a new column (reason as tooltip when narrow). The confirm dialog shows each file's reason with a checkbox to drop it from the batch.

## Risks / Trade-offs

- Group by name can lump two different products with the same base name → the reason names the newer version, so the user sees what is kept; Recycle Bin makes it reversible.
- The newest setup of a product that is not installed is Review, not Delete: the tool cannot know whether it is still needed.
