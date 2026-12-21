## Context

`cleanup::leftovers` already finds folders for one app after its uninstall, `common::is_safe_leftover` limits removals to folders one level under the leftover roots, and `cleanup::delete_leftover` recycles them (through the elevated helper outside the profile).

## Goals / Non-Goals

**Goals:** one scan in a few seconds without admin; ratings the user can trust; reuse the leftover safety rules.

**Non-Goals:** registry leftovers, browser and Electron app caches (locked while the app runs), Windows Update / Delivery Optimization / `C:\Windows\Temp` (need admin and are Windows' own job), permanent delete.

## Decisions

- **D1 Left behind.** One `read_dir` per leftover root; a folder is skipped when `is_safe_leftover` refuses it, an app's install dir equals it or sits inside it (or the other way round), a package root is inside it, it is a Windows / Microsoft folder, or its name belongs to an app: the app's name, publisher, first word or exe names match the whole folder name, a prefix or suffix of it, or one part of a dotted / dashed name (`dev.prism.manager` → prism), ignoring generic parts like "desktop" or "updater". Matching errs towards "owned": a skipped folder only hides junk. Stats by jwalk: size, files, newest change, has programs, has documents.
- **D2 Groups.** Temp, crash dumps (`Local\CrashDumps`, `Local\Microsoft\Windows\WER\ReportArchive|ReportQueue`) and caches are one item each; its entries are recycled one by one so a locked file only skips itself. Temp entries count by their newest file.
- **D3 Ratings** as in the spec; Review reasons are joined ("Contains programs · Changed 3 days ago").
- **D4 State.** The last scan lives in a static in `junk.rs`; `junk_clean(paths)` only acts on paths from it and re-checks company and mode. ponytail: static, one engine per process.
- **D5 UI.** Mirrors the Installers view: groups with totals, checkboxes, Safe/Review/Company badges, reason, Show in folder; banner "N safe items · size" with Clean; confirm dialog. Basic hides machine-wide and Company items and says how many.

## Risks / Trade-offs

- A folder of a tool Toolshed does not know (no uninstall entry, not portable) looks left behind → it is Review when it has programs or changed recently, and everything goes to the Recycle Bin.
- Very large items may exceed the Recycle Bin size; Windows then deletes them permanently → the confirmation says so for items over 1 GB.
