# State
Updated: 2026-12-29 · by: Claude Opus 5.6

## Active task
None. Progress of the rescue USB and of sending to the cloud (I-008, I-009) and the box with the free space of all drives (D-031) are committed, not pushed.
The user runs the installed copy in `C:\Program Files\AWBack` and has these changes there since 2026-12-29; `dist` still holds 0.2.0 as released.
The home pictures of the READMEs still show the old box.
Version 0.2.0 is the newest on GitHub Releases; a 0.2.1 with these changes is not made.

## Done recently (2026-12-29)
- Progress and texts of the rescue USB, the ISO and the cloud copy (I-008, I-009, N-018). Box of all drives (D-031). Window 29/29, unit tests 15/15, clippy clean.
- The day before: several clouds (D-030), settings as a sheet (D-029), cloud copy (D-027), installer (D-028), English (D-026).

## Next steps
- Introduction of the program for amirweb.me (Persian, features only): a draft in the site's panel; the user publishes it after testing a restore.
  With a new release its download link and SHA-256 change too. Local copy `docs/blog/awback-intro.md`, not in git.
1. The folder: close Claude and the window, rename `D:\Rust_Source\wimback` to `AWBack`, save each schedule again in the
   window (tasks hold the full path), and fix the path in the `projects` registry.
2. User opens `dist\AWBack-gui.exe`; the list of backups made with the old name must still be there.
3. User sets up the folder backup that Acronis does now (7 days, 15:01 daily), then takes the first backup of C (about 470 GB, NTFS or exFAT).
4. The rescue USB was made on 2026-12-29 (Silicon Power 8 GB, by 0.2.0; its boot.wim passed verify). Start the real PC from it, walk to the confirmation page and go back.

## Left out on purpose
Splitting (NTFS/exFAT only), incremental chains, nonstop, mobile. Second copy: a second folder plan.
Not there yet, on request: runs while nobody is signed in, delay of missed runs, all hidden or system files left out, paths left out with
several folders, e-mail.

## Untested / needs the user
- `e2e-folders.ps1` on 2026-12-28: 44 of 45, all of the cloud part; the one failure was the test itself, corrected since but not run again.
- Cloud: works with a real S3 (Arvan, 2026-12-28, N-016: 42 MB sent after a backup in 79 s, downloaded in 17 s, identical). Not tried: a real server, Google Drive (also not its editing, which signs in again), a file of hundreds of GB; a scheduled run that sends to the cloud.
- English: a recovery USB or ISO made by the program itself (needs an administrator; the ISO of the test was put together by hand), the menu
  next to the clock (only that setting it gives no error), the message of a real failed schedule. `e2e-folders.ps1` was not run again (needs an administrator).
- `C:\awb-shot` holds a made-up `PC-C.wim` of a test; delete it, or the recovery window lists it.
- `--shutdown` really turning the PC off, and moving a file of hundreds of GB. Rename, move and delete from the window were tried up to the
  administrator check; the commands behind them ran in the e2e test.
- Recovery window: a damaged backup (must end on the failure page with nothing erased); opening a BitLocker drive with the key or the password (the page was only looked at), the mouse in WinPE, a 4K screen.
- WinPE of the installed ADK stopped once with a blue screen in the VM before AWBack started (N-010).
- The logon and lock triggers of backups (the start of the window at sign-in works: 2026-12-29).
- Moving the real window data of the old name was tried only with a made-up folder.
- A run killed half-way (power cut, sign-out) leaves no line in the log and no message, and `--after` does not run.
- In the GUI: cancel, saving a schedule, shutdown after a backup, making an ISO, and the new progress with a real USB disk. They need an administrator or a person.
  A real backup with sending to S3 and making a USB disk worked (2026-12-28 and 29).
- `test/e2e.ps1` (boot files, whole disk, USB) was not run again since `main.rs` became `lib.rs`. It needs a normal
  elevated window outside the Claude app (N-001, N-007).
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- Starting from a real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- First backup speed of C: Defender scans every file read and holds unknown programs for seconds (N-019). A second run of the same plan took half the time.
- Public GitHub repo, MIT licence (chosen by the user): `akmfad1/AWBack`, branch `main`. The programs in `dist` are not in git; build and copy them.
- Drive D is nearly full; build with `CARGO_TARGET_DIR` on C if needed.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 7ab5e94 2026-12-28 New pictures with the cloud copy, readmes brought up to 0.2.0 · 11 uncommitted
**Last log entry:** 2026-12-29 08:49 · main@7ab5e94 · Two real runs measured (Defender, N-019); box with the free space of all drives (D-031)
<!-- auto:end -->
