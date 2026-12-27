# Decisions
Format: `### D-NNN · date · title`, then decision / why / rejected.

### D-001 · 2026-12-27 · Rust CLI around wimlib-imagex, file-based WIM
- decision: call the bundled wimlib-imagex.exe; no own image format, no GUI in v1
- why: little code, opens in 7-Zip, restores to smaller disks
- rejected: own block engine (own format, mount and restore tools; changed-block tracking needs a signed kernel driver)

### D-002 · 2026-12-27 · Backups read every file; --update-of is not used
- decision: append without --update-of
- why: it trusts timestamps, which Windows does not update for files held open (SQL Server); wimlib's docs also call it unreliable on Windows
- rejected: faster incremental runs that could silently miss changes

### D-003 · 2026-12-27 · Old backups are soft-deleted; compact is manual
- decision: delete --soft after the new backup is verified; 'compact' rewrites the file on request
- why: a rewrite needs free space as large as the image; --unsafe-compact is not crash-safe

### D-004 · 2026-12-27 · Restore sets C: in the offline registry and leaves the host's firmware alone
- decision: write DMIO:ID:+partition GUID to MountedDevices\\DosDevices\C: ; pass /nofirmwaresync to bcdboot outside WinPE
- why: a new partition has a new GUID and Windows could start with another letter; restoring to a second disk must not change this PC's boot order

### D-005 · 2026-12-27 · GUI with Tauri; recovery USB stays on the CLI
- decision: separate crate gui/ (wimback-gui.exe, administrator manifest) in plain HTML/CSS/JS, Persian; it runs wimback.exe for jobs. Replaces 'no GUI' of D-001
- why: the user asked for a modern, bold UI; same stack as mi-home-desktop. WinPE has no WebView2, so the tested CLI stays there
- design: the window colour is the backup status (green fresh, amber over 7 days, red problem, blue working), backups are layers
- rejected: egui/Slint for one UI in both places (weaker Persian text and look, WinPE part would need new tests)

### D-006 · 2026-12-27 · Scheduled task is made from XML
- decision: schtasks /XML with StartWhenAvailable, no battery limits, no time limit
- why: plain schtasks options skip a run missed while the PC was off, stop on battery and limit the command line to 261 characters
