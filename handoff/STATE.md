# State
Updated: 2026-12-28 · by: Claude Opus 5.6

## Active task
Stages 1 and 2 of the plan for the remaining Acronis features are done, committed and built in `dist`.
The window has a new look (D-015), committed and built in `dist`.
Nothing has been tried with a real backup disk on the real PC.

## Done recently (stage 2)
- `schedule --on connect|logon|lock`: at most one backup a day, silent without the backup disk (`--if-due`, D-013).
- `--before` / `--after` commands (D-014). Both are in the settings page of the window.
- The rescue USB has BitLocker, and `restore` asks for the recovery key or password of locked drives (I-003).
- `test/e2e-folders.ps1`: 32 of 32 passed on 2026-12-28, including a run started by a connected virtual disk. The rescue USB image was
  booted in a VM and opened an encrypted disk. The settings page was driven in the real window (debug build, not elevated).

## Done recently (new look, 2026-12-28)
- `gui/ui` only: sidebar with the state of every backup, chart of what each run added, progress page with speed, dark and light.
- Every page was seen with made-up data in a browser, dark and light, also at the smallest window size. In the real window (debug, not
  elevated) with a made-up image: list, verify with live speed, files, extract and delete worked without script errors.

## Next steps
1. User opens `dist\wimback-gui.exe` and sets up the folder backup that Acronis does now (7 days, 15:01 daily).
2. User connects an external disk (C uses about 470 GB; NTFS or exFAT) and takes the first backup of C.
3. Make the rescue USB, boot from it and stop before typing ERASE.

## Left out on purpose
Splitting (NTFS/exFAT only), incremental chains, nonstop, mobile, cloud. Second copy: a second folder plan.

## Untested / needs the user
- The logon and lock triggers were created but never fired in a test; only the connected disk was.
- A run killed half-way (power cut, sign-out) leaves no line in the log and no message, and `--after` does not run.
- In the GUI: a real backup, cancel, saving a schedule, shutdown after a backup, making a USB disk, the folder pickers, the
  release build with its administrator prompt. They need an administrator or a person.
- `test/e2e.ps1` (boot files, whole disk, USB) was not run again since `main.rs` became `lib.rs`. It needs a normal
  elevated window outside the Claude app (N-001, N-007).
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- A real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- First backup speed of C: Defender scans every file read (365 MB / 9.6k files took 10 s cold, 2.5 s warm).
- Private GitHub repo: `akmfad1/wimback`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · d131137 2026-12-28 Add event schedules, commands around a backup and BitLocker rescue · 8 uncommitted
**Last log entry:** 2026-12-28 09:37 · main@d131137 · New look of the window after Prism and Argus
<!-- auto:end -->
