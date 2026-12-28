# State
Updated: 2026-12-28 · by: Claude Opus 5.6

## Active task
Features after Acronis (menu of each backup, list of exclusions with + and -, source and target cards, retry, shutdown, priority, compression,
rename, move, delete) are done, built in `dist` and tested (D-021 to D-024). Committed and pushed on `main`.

## Done recently (2026-12-28)
- `e2e-folders.ps1` 41/41 (names for drives, move, discard, retry), window test over CDP 27/27 with made-up backups.
- Recovery window tried in WinPE: one partition, whole disk, stopping during the check, console and restart buttons. `restore` in text is still there.
- `AWBack iso FILE` and a button on the rescue page (D-017). Its boot was tried in VMware up to the restore question, also with Secure Boot (I-004).
- Page "تنظیمات برنامه": start at sign-in (task `AWBack`), stay next to the clock, theme, text size, days until amber (D-018).
- Window buttons and select boxes after the user's pictures. The page no longer overflows with a long path in a small window.
- A failed scheduled backup is shown by `AWBack-gui.exe --message` (D-019).
- The user's task `wimback حیح` was moved to `AWBack حیح` with the new program. GitHub repo and the `projects` registry were renamed.

## Next steps
1. The folder: close Claude and the window, rename `D:\Rust_Source\wimback` to `AWBack`, save each schedule again in the
   window (tasks hold the full path), and fix the path in the `projects` registry.
2. User opens `dist\AWBack-gui.exe`; the list of backups made with the old name must still be there.
3. User sets up the folder backup that Acronis does now (7 days, 15:01 daily), then takes the first backup of C (about 470 GB, NTFS or exFAT).
4. Make the rescue USB again (older ones have only the text), start the real PC from it, walk to the confirmation page and go back.
5. `dist\AWBack-gui.old.exe` is the window that was running during the build; delete it when the program was closed once.

## Left out on purpose
Splitting (NTFS/exFAT only), incremental chains, nonstop, mobile, cloud. Second copy: a second folder plan.
Not there yet, on request: runs while nobody is signed in, delay of missed runs, all hidden or system files left out, paths left out with
several folders, e-mail.

## Untested / needs the user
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
- Private GitHub repo: `akmfad1/AWBack`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Drive D is nearly full; build with `CARGO_TARGET_DIR` on C if needed.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 88c7c17 2026-12-28 Add a menu for each backup, an exclusion list, retry, rename, move an… · 1 uncommitted
**Last log entry:** 2026-12-28 11:46 · main@6d860c7 · Acronis-like menu, exclusions with + and -, cards, retry, shutdown, rename, move, delete
<!-- auto:end -->
