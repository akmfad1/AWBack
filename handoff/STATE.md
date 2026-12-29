# State
Updated: 2026-12-29 · by: Claude Opus 5.6

## Active task
Speed of a backup of the whole drive C: Defender was the cause (I-014, N-037). With AWBack.exe and wimlib-imagex.exe excluded it runs at the full
speed of drive E. The run of 19:36 failed after 91 minutes on a file that is only on the phone (I-015); such files are left out now, tried with a
snapshot, committed and installed (still called 0.3.1, not pushed).

First:
1. The user runs the whole drive C again. When it is good: close I-014 and compare with Acronis (185.35 GB in 89 minutes, N-036).
2. After that run the user removes the exclusions, both in one command as administrator:
   `Remove-MpPreference -ExclusionProcess "C:\Program Files\AWBack\AWBack.exe","C:\Program Files\AWBack\wimlib\wimlib-imagex.exe"`
3. I-016: one unreadable file must not end a backup. Proposed to the user for after that run.
4. `test/e2e.ps1` and `test/e2e-folders.ps1` not run since the changes of 2026-12-29 (unit tests 20/20). `E:\AWBack-test` can be deleted.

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
**Open issues:** I-014 A backup of the whole drive C still writes next to nothing in the first 13 minutes, although files are opened ahead (D-035), I-016 Any file that wimlib cannot read still ends a backup of hours, and its name is not in the log
**Git:** main · cdb9ada 2026-12-29 Files that are only online (OneDrive, a phone) are left out instead o… · 5 uncommitted
**Last log entry:** 2026-12-29 21:23 · main@cdb9ada · I-015 fixed and tried with a snapshot; the changes of the day committed; I-016 for other unreadable files
<!-- auto:end -->
