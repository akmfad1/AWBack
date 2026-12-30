# State
Updated: 2026-12-30 · by: Claude Opus 5.6

## Active task
None. The whole drive C is backed up: 175.72 GB in 87 minutes, a little smaller and as fast as Acronis (N-038); I-014 closed. The build with I-015
is installed, still called 0.3.1, not pushed or released. I-016 (an unreadable file no longer ends a backup) is done and tried with small snapshots;
committed (00f68ac). The build of 2026-12-29 23:43 (I-016 and D-036) is installed since 2026-12-30, the same files as in `dist`. The new texts of the window were not looked at in the window.

First:
1. The exclusions in Defender are still set for the installed program (2026-12-29). The new version has a switch for them (D-036, Program settings,
   General, Speed); the user decides there whether they stay.
2. The new file `E:\WinBackUP\AK1NUC-NUC2Win.wim` was not checked as a whole (the plan has no check at the end) and never restored. The user wants
   the check later (75 to 80 minutes, only reads).
3. Ready for a release: on 2026-12-30 `test/e2e.ps1` 24/24 and `test/e2e-folders.ps1` 46/46 with the build in `dist` (cacd33e), unit tests 21/21.
   Still to do: raise the version, build, installer, push, release (README of handoff). `E:\AWBack-test` and `C:\AWBack-e2e` (150 MB, these tests) can be deleted.

## Next steps
1. Try in the real window: the switch for Defender, and the texts about files that could not be read; the uninstaller removes the exclusions.
2. Decide D-035 again (16 threads load the PC when there is no exclusion).
3. The slow stretches with small files (N-037): find out whether wimlib's single reader is the limit.
4. Wanted by the user: foretell the end early, as Acronis does at 1.6 %; now only from 2 % on (`remaining` in gui/ui/app.js).
5. Drive E on a USB 3 port or cable: 41 MB/s is its limit now (N-034).
6. Ideas, not decided: go on after a cancelled first backup (N-035); put Winre.wim back at a whole-disk restore (N-032).
7. The user: validate `E:\My partitions.tibx`, delete `E:\AWBack-write-test.tmp` (480 MB, left by a test), make the rescue USB again (it is of b0b97cf)
   and try it with Secure Boot, try the emptied storage and `cloud delete` with the real S3, publish draft 517 (local copy
   `docs/blog/awback-intro.md`; a PATCH drops picture captions unless sent as image titles), save each schedule again (new folder name).
8. Waiting for an answer: check of the file weekly instead of after every backup (N-025).
9. Boot files signed with the certificate of 2023 (last line of D-034). Daily folder backup like in Acronis (7 days, 15:01).

## Left out on purpose
Splitting, incremental chains, nonstop, mobile. On the recovery disk: backups of folders, a new folder, network shares (D-033).
On request only: runs while nobody is signed in, delay of missed runs, all hidden files left out, e-mail.

## Untested / needs the user
- Recovery disk: the new pages from a real USB stick, with the mouse, on a 4K screen, in English in WinPE, a damaged backup (must end on the
  failure page with nothing erased). `AWBack add-on`: the installer of Microsoft to its end; a computer without WinRE.
- After `test/e2e-folders.ps1` of 2026-12-30: the user has not yet confirmed that the list of the window is still there (N-024).
- D-032 with a source on a hard disk.
- Cloud: a real server, Google Drive, a file of hundreds of GB, a scheduled run that sends.
- Window: cancel, schedule, shutdown after a backup, ISO; `--shutdown` for real; logon and lock triggers.
- A run killed half-way (power cut) leaves no line in the log, and `--after` does not run.
- A SQL Server copy was checked page by page (N-020), not attached with DBCC CHECKDB.
- A real Windows 11 image in the VM (it was WinPE). Keep Acronis until a real restore has been proven.
- Public repo `akmfad1/AWBack`, MIT; `dist` is not in git. Drive D is nearly full: `CARGO_TARGET_DIR` on C if needed.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · cacd33e 2026-12-30 Switch in the settings that keeps Windows Defender from scanning the … · 3 uncommitted
**Last log entry:** 2026-12-30 08:32 · main@cacd33e · Both end-to-end tests passed with the build of cacd33e: e2e 24/24, folders 46/46
<!-- auto:end -->
