# State
Updated: 2026-12-28 · by: Claude Opus 5.6

## Active task
None. Version 0.1.0 is on GitHub Releases and the repository is public (2026-12-28). The next change needs a new version number.

## Done recently (2026-12-28)
- Program settings as a sheet over the window (D-029), light/dark and gear buttons below the side column, About with the version, the repository and a check
  for a new version. Window over CDP: settings 15/15, cloud path 22/22, About 3/3.
- Cloud copy (D-027), optional tools and installer (D-028), English version (D-026).

## Next steps
0. The pictures in `docs/images` still show the old side column; make them again. Connect a real storage and send a small folder backup.
1. The folder: close Claude and the window, rename `D:\Rust_Source\wimback` to `AWBack`, save each schedule again in the
   window (tasks hold the full path), and fix the path in the `projects` registry.
2. User opens `dist\AWBack-gui.exe`; the list of backups made with the old name must still be there.
3. User sets up the folder backup that Acronis does now (7 days, 15:01 daily), then takes the first backup of C (about 470 GB, NTFS or exFAT).
4. Make the rescue USB again (older ones have only the text), start the real PC from it, walk to the confirmation page and go back.

## Left out on purpose
Splitting (NTFS/exFAT only), incremental chains, nonstop, mobile. Second copy: a second folder plan.
Not there yet, on request: runs while nobody is signed in, delay of missed runs, all hidden or system files left out, paths left out with
several folders, e-mail.

## Untested / needs the user
- `e2e-folders.ps1` on 2026-12-28: 44 of 45, all of the cloud part; the one failure was the test itself, corrected since but not run again.
- Cloud: a real S3, server or Google Drive, a file of hundreds of GB.
- English: a recovery USB or ISO made by the program itself (needs an administrator; the ISO of the test was put together by hand), the menu
  next to the clock (only that setting it gives no error), the message of a real failed schedule. `e2e-folders.ps1` was not run again (needs an administrator).
- `C:\awb-shot` holds a made-up `PC-C.wim` of a test; delete it, or the recovery window lists it.
- `--shutdown` really turning the PC off, and moving a file of hundreds of GB. Rename, move and delete from the window were tried up to the
  administrator check; the commands behind them ran in the e2e test.
- Recovery window: a damaged backup (must end on the failure page with nothing erased); opening a BitLocker drive with the key or the password (the page was only looked at), the mouse in WinPE, a 4K screen.
- WinPE of the installed ADK stopped once with a blue screen in the VM before AWBack started (N-010).
- The start at sign-in: the task was made and removed in a test, but no real sign-in. The logon and lock triggers of backups likewise.
- Moving the real window data of the old name was tried only with a made-up folder.
- A run killed half-way (power cut, sign-out) leaves no line in the log and no message, and `--after` does not run.
- In the GUI: a real backup, cancel, saving a schedule, shutdown after a backup, making a USB disk or an ISO, the folder pickers, the
  release build with its administrator prompt. They need an administrator or a person.
- `test/e2e.ps1` (boot files, whole disk, USB) was not run again since `main.rs` became `lib.rs`. It needs a normal
  elevated window outside the Claude app (N-001, N-007).
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- A real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- First backup speed of C: Defender scans every file read (365 MB / 9.6k files took 10 s cold, 2.5 s warm).
- Public GitHub repo without a licence file (the user has to choose one): `akmfad1/AWBack`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Drive D is nearly full; build with `CARGO_TARGET_DIR` on C if needed.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · ce9a7a0 2026-12-28 Let the folder test find the message window again · 17 uncommitted
**Last log entry:** 2026-12-28 16:26 · main@ce9a7a0 · Settings sheet, About, first public release v0.1.0
<!-- auto:end -->
