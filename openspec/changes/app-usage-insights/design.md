## Context

`app-inventory-foundation` gives each app a last-used date from UserAssist (dates only), BAM and Prefetch (file date only). Nothing counts launches, nothing tells direct from indirect, and apps are not linked. Toolshed already stays in the tray, so it can watch processes itself.

## Goals / Non-Goals

**Goals:** launch counts and running time per app per day, direct vs indirect with the launcher, Windows history for the time before Toolshed, a use rate with a stated basis, "used by" / "uses" links, a warning before removing a used app.

**Non-Goals:** catching processes shorter than the poll interval (needs ETW and admin), scanning project folders for `package.json`, PE import analysis for VC++ runtime users, SRUM, syncing usage to Firebase.

## Decisions

1. **Poll processes every 2 s (ToolHelp snapshot), unelevated.** New processes only are queried (`QueryFullProcessImageNameW`, creation time to rule out pid reuse). Cost is a few ms per poll. Alternative: ETW or WMI process-start events need admin and a service; polling misses processes under 2 s (quick CLI calls). Upgrade path: ETW in the helper.
2. **Direct = parent is a shell.** Parent exe in {explorer, Start/search hosts, cmd, powershell, pwsh, Windows Terminal, conhost, bash, wsl}, a Store app started by `svchost`, or the parent already gone (launchers like `Update.exe`). Everything else is indirect, and the parent's app (or exe name) is the launcher. A child whose parent is the same app is not a launch. Processes running when recording starts count toward running time only.
3. **Exe-to-app matching is shared** with last-used matching: exact exe, else longest install-folder prefix. It is built once per poll from the inventory.
4. **Storage:** redb table `usage` with id → JSON `{days: {day: {d, i, s}}, by: {launcher: {name, id, n, last}}, ua, pf}`, plus meta `recording_since`. Held in memory, written every 60 s and on exit. Days older than 400 are dropped.
5. **Windows history:**
   - UserAssist bytes 4..8 are the run count and 12..16 the focus time in ms. Several entries for one app (exe and shortcut) take the max, not the sum, so they are not double counted.
   - Prefetch files (Win10+ `MAM\x04`) are decompressed with `RtlDecompressBufferEx` (XPRESS_HUFF). The header gives up to 8 run times at 0x80 and the run count at 0xD0, or at 0xC8 when the file-information block is 216 bytes (metrics offset 0x12C). The exe's full path comes from the file-name strings and is matched without the volume part.
6. **Use rate:** Toolshed records if 7 or more days are recorded (runs in the last min(span, 30) days, per week); else Prefetch run times (runs / span); else the UserAssist count / weeks since install. The basis string goes to the UI.
7. **Links are computed on demand** from the inventory (about 400 apps, a few ms):
   - package host by manager (name patterns; pip uses the package's Python path or version);
   - MSI `Installer\Dependencies\*\Dependents` (skipping the app's own bundle parent);
   - Store `Package.Dependencies()`, stored on the app as `uses`;
   - recorder launchers.
   Nothing is cached, so links are never stale.
8. **Usage is sent on request** (`get_usage(id)` when the preview opens), not inside every `App` event, so list updates stay small.
9. **Start with Windows** is an HKCU `Run` value `"<exe>" --hidden`. It is added at start unless the user turned it off (meta flag).

## Risks / Trade-offs

- [Short-lived CLI runs are missed] → Prefetch covers totals after a deep scan; documented ceiling, ETW later.
- [Prefetch layout varies across Windows builds] → bounds and plausibility checks on times and counts; a file that fails is skipped, falling back to its file date.
- [Shell children counted as direct, e.g. `npm run` scripts through `cmd`] → accepted: a terminal launch is what the user typed.
- [Recording only while Toolshed runs] → start with Windows on by default, and the recording start date is shown.
