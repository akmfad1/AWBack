# State
Updated: 2026-12-27 · by: Claude Opus 5.6

## Active task
The Persian window (`gui/`, `wimback-gui.exe`) and new CLI commands are written. Nothing has been tried
with a real backup disk on the real PC.

## Done recently
- GUI: home (status colour, layers, progress, cancel), files (browse, search, copy out), schedule, rescue USB.
- CLI: `extract`, `delete`, `unschedule`; the schedule makes up missed runs; the PC does not sleep during a job.
- Tested in the real window on a made-up image: verify, extract (bytes equal), refusal to overwrite, search, delete, compact.
- The schedule XML passes Task Scheduler's validate-only check; nothing was registered.
- Restored the missing `.cargo/config.toml` (static CRT).

## Next steps
1. User opens `dist\wimback-gui.exe`, connects an external disk (C uses about 467 GB; NTFS or exFAT) and takes the first backup.
2. Connect a USB stick, make the rescue USB, boot from it and stop before typing ERASE.
3. After the first good backup, turn the schedule on.

## Untested / needs the user
- In the GUI: a real backup (its progress screen was only fed with sample lines), cancel, saving a schedule, making a USB
  disk, the folder pickers, the release build with its administrator prompt. They need an administrator or a person.
- `test/e2e.ps1` was not run again after `main.rs` became `lib.rs`; the restore and USB code itself did not change. It needs a
  normal elevated window (N-001).
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- A real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- First backup speed: Defender scans every file read (365 MB / 9.6k files took 10 s cold, 2.5 s warm).
- Private GitHub repo: `akmfad1/wimback`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 031d736 2026-12-27 wimback 0.1.0: live Windows backup to WIM and WinPE restore · 15 uncommitted
**Last log entry:** 2026-12-27 21:29 · main@031d736 · Persian GUI, extract/delete/unschedule, schedule from XML
<!-- auto:end -->
