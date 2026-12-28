# State
Updated: 2026-12-28 · by: Claude Opus 5.6

## Active task
Features the user knows from Acronis were added (D-007 to D-010), committed and built in `dist`.
Nothing has been tried with a real backup disk on the real PC.

## Done recently
- CLI: backups of folders (`--name`, `--folder`), `--exclude`, `--keep-days`, `--compact`; schedules with several times
  or days, `--every`, `--date`, `--wake`; `wimback.log` has numbers for each run.
- GUI: several backups side by side, settings page (replaces the schedule page), report page, shutdown after a manual backup.
- `test/e2e-folders.ps1` (new, about 40 s, works from the Claude app with a UAC prompt): 17 of 17 passed on 2026-12-28,
  with VSS, an open file, drive backup and restore, and a real task made and removed.
- The GUI pages were driven in the real window (debug build, no administrator): no script errors.

## Next steps
1. User opens `dist\wimback-gui.exe` and sets up the folder backup that Acronis does now (7 days, 15:01 daily).
2. User connects an external disk (C uses about 470 GB; NTFS or exFAT) and takes the first backup of C.
3. Make the rescue USB, boot from it and stop before typing ERASE.

## Untested / needs the user
- In the GUI: a real backup, cancel, saving a schedule, shutdown after a backup, making a USB disk, the folder pickers, the
  release build with its administrator prompt. They need an administrator or a person.
- `test/e2e.ps1` (boot files, whole disk, USB) was not run again since `main.rs` became `lib.rs`. It needs a normal
  elevated window outside the Claude app (N-001).
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- A real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- First backup speed of C: Defender scans every file read (365 MB / 9.6k files took 10 s cold, 2.5 s warm).
- Private GitHub repo: `akmfad1/wimback`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 69846fe 2026-12-27 Add Persian GUI, file recovery and a schedule that makes up missed runs · 15 uncommitted
**Last log entry:** 2026-12-28 08:39 · main@69846fe · Acronis-like features: folder backups, exclusions, retention by days, schedules, report
<!-- auto:end -->
