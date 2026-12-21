## Context

The engine already walks folders with `jwalk` + `rayon`, reads PE headers (`needs.rs`), has a name normaliser (`norm`) and a Recycle Bin helper (`common::recycle`). The deep scan needs elevation; this view must not. One fixed drive on this PC (C:, ~290 GB used).

## Goals / Non-Goals

**Goals:** unelevated, parallel walk of all fixed drives; low false positives for setup .exe files; tags that follow the live inventory.

**Non-Goals:** running installers, using them for restore (later Firebase restore work), reading MSIX manifests, deduplicating identical files by hash.

## Decisions

- **D1 Walk.** `jwalk` per fixed drive (`GetLogicalDrives` + `GetDriveTypeW == DRIVE_FIXED`), no link following. Skipped folders: `\Windows` (except `\Windows\Installer`), `$Recycle.Bin`, `System Volume Information`, `node_modules`, `.git`. Extensions: msi, msix, msixbundle, appx, appxbundle, exe.
- **D2 Which .exe is a setup.** Uninstallers (name contains `unins`, or inside an `uninstall` folder) and GNU `install.exe` → no. Otherwise yes if any holds: file name or version info (FileDescription, ProductName, OriginalFilename) contains setup / install / redist / bootstrap; the PE has a `.wixburn` section (WiX Burn bundles); an NSIS overlay (`NullsoftInst` right after the last section). Version info is read with `GetFileVersionInfoW`; it is skipped for exes in Program Files folders unless the name already says setup, keeping the walk fast.
- **D3 Metadata.** MSI: `ProductName`, `ProductVersion`, `Manufacturer`, `ProductCode` from the Property table via msi.dll (read-only open). EXE: version info `ProductName` (else FileDescription minus "setup"), `ProductVersion` (else FileVersion), `CompanyName`. MSIX/APPX: file name `Name_Version_...`. Fallback for all: split the file name at the first version-like token.
- **D4 Tagging** happens on every `installers` call against the current inventory (no rescan): MSI ProductCode equals a registry app key → Installed. Else compare `base()` names: lowercase, drop parentheses, tokens with digits (versions, x64, 64-bit), and words setup/installer/install/windows/win/bit, then `norm`. Exact match first; else one name starting or ending with the other (`firefox` → "Mozilla Firefox") when the shorter has ≥ 5 chars; else a short name equal to the app name's first word (`vlc` → "VLC media player"), never a bare vendor name. Dev packages (npm, pip, cargo, go, dotnet, vscode) are never matched; scoop/choco and portable apps are, except portable entries that are themselves listed setup files. Versions are cut to their leading number (`4.13.39+e6ff` → 4.13.39). Among matches, one with an equal version wins. Versions compare as number lists with trailing zeros dropped and must be equal (2.47.1 = 2.47.1.0, 3.0 ≠ 3.0.24).
- **D5 Storage.** Results are written to `installers.json` in the data folder; on rescan a file whose size and mtime are unchanged reuses its stored metadata (no PE/MSI read).
- **D6 API.** `installers(refresh: bool)`: returns stored list tagged; with `refresh` it rescans first (async, blocking pool). `recycle_installers(paths)`: only accepts paths in the stored installer list; returns the ones that could not be moved. Packages (.msix/.appx) inside Program Files are app parts and are not listed.
- **D7 UI.** `vs.view = 'installers'` swaps AppList/PreviewPane/Toolbar for `InstallerList.svelte` (same row look, plain list since a few thousand rows render fine, chips for tag filters, Rescan button). Sidebar count comes from the last loaded list.

## Risks / Trade-offs

- Name matching can give false "Installed" for similar product names → exact match first, minimum length for containment; versions shown side by side so the user can judge.
- Setup programs without any marker (rare custom installers) are missed. ponytail: add more framework signatures (InstallShield, Advanced Installer) if they show up.
- A full walk of a large drive takes seconds to tens of seconds → the stored list shows instantly and the rescan runs in the background.
