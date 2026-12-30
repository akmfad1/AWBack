# State
Updated: 2026-12-30 · by: Claude Opus 5.6

## Active task
None. 0.3.2 is released on GitHub (2026-12-30): switch for Defender (D-036), files that are only online or cannot be read are left out (I-015,
I-016). The whole drive C is backed up: 175.72 GB in 87 minutes, a little smaller and as fast as Acronis (N-038). 0.3.2 is
installed on this computer. After it, not released: the check after every backup is off at first (D-037); built into `dist` with the installer, still called 0.3.2.

First:
1. D-037 is committed, not released. With its release the draft 517 has to change: it says that every backup is checked.
2. The new file `E:\WinBackUP\AK1NUC-NUC2Win.wim` was not checked as a whole (the plan has no check at the end) and never restored. The user wants
   the check later (75 to 80 minutes, only reads).
3. `E:\AWBack-test` and `C:\AWBack-e2e` (150 MB, the tests of 2026-12-30: e2e 24/24, folders 46/46) can be deleted, and `C:\AWBack-speed` (N-040).

## Next steps
1. Try: the texts of the window about files that could not be read; that the uninstaller removes the exclusions. (Switch for Defender: the user found it right, 2026-12-30.)
2. D-035 stays when the programs are excluded in Defender: measured, 25 to 41 % less time (N-040). Still open: a whole drive without the exclusion, where 16 threads load the PC.
3. The slow stretches with small files (N-037): find out whether wimlib's single reader is the limit.
4. Wanted by the user: foretell the end early, as Acronis does at 1.6 %; now only from 2 % on (`remaining` in gui/ui/app.js).
5. Drive E on a USB 3 port or cable: 41 MB/s is its limit now (N-034).
6. Ideas, not decided: go on after a cancelled first backup (N-035); put Winre.wim back at a whole-disk restore (N-032).
7. The user: validate `E:\My partitions.tibx`, delete `E:\AWBack-write-test.tmp` (480 MB, left by a test), make the rescue USB again (it is of b0b97cf)
   and try it with Secure Boot, try the emptied storage and `cloud delete` with the real S3, publish draft 517 (local copy
   `docs/blog/awback-intro.md`; a PATCH drops picture captions unless sent as image titles), save each schedule again (new folder name).
8. Boot files signed with the certificate of 2023 (last line of D-034). Daily folder backup like in Acronis (7 days, 15:01).

## Left out on purpose
Splitting, incremental chains, nonstop, mobile. On the recovery disk: backups of folders, a new folder, network shares (D-033).
On request only: runs while nobody is signed in, delay of missed runs, all hidden files left out, e-mail.

## Untested / needs the user
- Recovery disk: the new pages from a real USB stick, with the mouse, on a 4K screen, in English in WinPE, a damaged backup (must end on the
  failure page with nothing erased). `AWBack add-on`: the installer of Microsoft to its end; a computer without WinRE.
- D-032 with a source on a hard disk.
- Cloud: a real server, Google Drive, a file of hundreds of GB, a scheduled run that sends.
- Window: cancel, schedule, shutdown after a backup, ISO; `--shutdown` for real; logon and lock triggers.
- A run killed half-way (power cut) leaves no line in the log, and `--after` does not run.
- A SQL Server copy was checked page by page (N-020), not attached with DBCC CHECKDB.
- A real Windows 11 image in the VM (it was WinPE). Keep Acronis until a real restore has been proven.
- Public repo `akmfad1/AWBack`, MIT; `dist` is not in git. Drive D is nearly full: `CARGO_TARGET_DIR` on C if needed.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 14d95f9 2026-12-30 Notes: the draft links 0.3.2 · 8 uncommitted
**Last log entry:** 2026-12-30 09:07 · main@14d95f9 · Measured: opening files ahead on 16 threads also pays with the exclusion in Defender; kept
<!-- auto:end -->
