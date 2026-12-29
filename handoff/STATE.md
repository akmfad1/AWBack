# State
Updated: 2026-12-29 · by: Claude Opus 5.6

## Active task
None. The whole drive C is backed up: 175.72 GB in 87 minutes, a little smaller and as fast as Acronis (N-038); I-014 closed. The build with I-015
is installed, still called 0.3.1, not pushed or released. I-016 (an unreadable file no longer ends a backup) is done and tried with small snapshots;
built into `dist` with its installer, but not installed; committed (00f68ac). The new texts of the window were not looked at in the window.

First:
1. The user removes the exclusions in Defender (still set on 2026-12-29 23:20), both in one command as administrator:
   `Remove-MpPreference -ExclusionProcess "C:\Program Files\AWBack\AWBack.exe","C:\Program Files\AWBack\wimlib\wimlib-imagex.exe"`
   Without them the next backup of the whole drive is slow again (I-014), see the switch below.
2. The new file `E:\WinBackUP\AK1NUC-NUC2Win.wim` was not checked as a whole (the plan has no check at the end) and never restored. The user wants
   the check later (75 to 80 minutes, only reads).
3. The user installs `dist\AWBack-setup.exe` (close the window first).
4. `test/e2e.ps1` and `test/e2e-folders.ps1` not run since the changes of 2026-12-29 (unit tests 21/21). `E:\AWBack-test` can be deleted.

## Next steps
1. A switch in the settings, off by default, that sets and removes both exclusions in one step and says what is no longer checked; removed with
   the program too. Proposed to the user, no answer yet: ask before building it.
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
- `test/e2e-folders.ps1` since N-024 (close the window first; afterwards the list N1, mypp, 45 must still be there):
  needs an administrator.
- D-032 with a source on a hard disk.
- Cloud: a real server, Google Drive, a file of hundreds of GB, a scheduled run that sends.
- Window: cancel, schedule, shutdown after a backup, ISO; `--shutdown` for real; logon and lock triggers.
- A run killed half-way (power cut) leaves no line in the log, and `--after` does not run.
- A SQL Server copy was checked page by page (N-020), not attached with DBCC CHECKDB.
- A real Windows 11 image in the VM (it was WinPE). Keep Acronis until a real restore has been proven.
- Public repo `akmfad1/AWBack`, MIT; `dist` is not in git. Drive D is nearly full: `CARGO_TARGET_DIR` on C if needed.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 00f68ac 2026-12-29 A file that cannot be read is left out and named instead of ending th… · 4 uncommitted
**Last log entry:** 2026-12-29 23:32 · main@2682f11 · I-016 fixed: unreadable files are found, left out and named; tried with real snapshots; not committed
<!-- auto:end -->
