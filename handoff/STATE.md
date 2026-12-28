# State
Updated: 2026-12-28 · by: Claude Opus 5.6

## Active task
Stage 1 of the plan for the remaining Acronis features is done, committed and built in `dist`.
Nothing has been tried with a real backup disk on the real PC.

## Done recently
- Failed runs are logged in `C:\ProgramData\wimback\wimback.log` too (I-002); the GUI report reads that log. Scheduled runs
  carry `--notify`: a Persian message in Windows, once a day while the runs keep failing (D-011).
- `--keep-first`, `--max-size <MB>` (GB in the GUI), more suggested exclusions for folders.
- `test/e2e-folders.ps1`: 23 of 23 passed on 2026-12-28. The settings page was driven in the real window (debug build).

## Next steps
1. User opens `dist\wimback-gui.exe` and sets up the folder backup that Acronis does now (7 days, 15:01 daily).
2. User connects an external disk (C uses about 470 GB; NTFS or exFAT) and takes the first backup of C.
3. Make the rescue USB, boot from it and stop before typing ERASE.

## Planned features (stage 2, proposed 2026-12-28, waiting for the user's yes)
Run when the backup disk is connected, at logon or lock (task XML triggers, at most one run a day); `--before`/`--after`
commands (SQL Server dump); BitLocker in the rescue USB (I-003).
Not worth it: splitting (NTFS/exFAT only), incremental chains, nonstop, mobile, cloud. Second copy: a second folder plan.

## Untested / needs the user
- A run killed half-way (power cut, sign-out) leaves no line in the log and no message.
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
**Open issues:** I-003 Rescue USB may not open a BitLocker backup disk
**Git:** main · b0e4114 2026-12-28 Add folder backups, exclusions, retention by days and fuller schedules · 12 uncommitted
**Last log entry:** 2026-12-28 09:03 · main@b0e4114 · Stage 1: failure log and message, --keep-first, --max-size
<!-- auto:end -->
