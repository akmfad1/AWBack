# State
Updated: 2026-12-29 · by: Claude Opus 5.6

## Active task
None. The rescue USB and ISO need no ADK any more (D-034): made from WinRE of the running Windows, tried in VMware with Secure Boot: window opens,
backup, restore of a whole disk that then started, BitLocker unlocked with the key, 2 GB of memory. `test/e2e.ps1` 24/24, unit tests 19/19.
Two bugs found on the way and fixed: I-011 (Secure Boot), I-012 (bcdboot with an older Windows; the bcdboot of the ADK of 2018 is not affected).
READMEs and all pictures are of the new version. 0.3.0 is released (2026-12-29, tag v0.3.0); the draft 517 on amirweb.me has its link and SHA-256, still unpublished.

The installed copy and the rescue USB of the user are of acf71f7 (from the ADK): both work.

## Next steps
0. 0.3.1 is built into `dist` (not committed, not released): copies removed by hand in the storage no longer give `repository does not exist`,
   and a copy can be removed (`cloud delete`, a button beside each copy). The user tries both with the real S3; then commit and release.
1. The user reads and publishes the post on amirweb.me (draft 517; local copy `docs/blog/awback-intro.md`, not in git). A PATCH of its markdown
   drops the picture captions unless they are sent as image titles.
2. The user installs the new build, makes the rescue USB again and tries it on a real computer with Secure Boot.
3. Waiting for the user's answer: check of the whole file not after every backup but, say, weekly (N-025; now only on or off, `set-verify`);
   exclusion in Defender (advice: no, the USB 2 link of E sets the pace, N-026).
4. Boot files signed with the certificate of 2023 for computers that no longer accept the one of 2011 (last line of D-034).
5. Drive E runs at USB 2 speed: the user tries another port or cable. Then the first backup of the whole drive C (about 470 GB, NTFS or exFAT).
6. The project folder has its new name `AWBack`: save each schedule again in the window (tasks hold the full path); path in the `projects` registry.
7. Daily folder backup like in Acronis (7 days, 15:01).

## Left out on purpose
Splitting, incremental chains, nonstop, mobile. On the recovery disk: backups of folders, a new folder, network shares (D-033).
On request only: runs while nobody is signed in, delay of missed runs, all hidden files left out, e-mail.

## Untested / needs the user
- Recovery disk: the new pages from a real USB stick, with the mouse, on a 4K screen, in English in WinPE, a damaged backup (must end on the
  failure page with nothing erased). `AWBack add-on`: the installer of Microsoft to its end; a computer without WinRE.
- `test/e2e-folders.ps1` since N-024 (close the window first; afterwards the list N1, mypp, 45 must still be there):
  needs an administrator.
- D-032 with hundreds of thousands of files, a source on a hard disk, cancelling half-way.
- Cloud: a real server, Google Drive, a file of hundreds of GB, a scheduled run that sends.
- Window: cancel, schedule, shutdown after a backup, ISO; `--shutdown` for real; logon and lock triggers.
- A run killed half-way (power cut) leaves no line in the log, and `--after` does not run.
- A SQL Server copy was checked page by page (N-020), not attached with DBCC CHECKDB.
- A real Windows 11 image in the VM (it was WinPE). Keep Acronis until a real restore has been proven.
- Public repo `akmfad1/AWBack`, MIT; `dist` is not in git. Drive D is nearly full: `CARGO_TARGET_DIR` on C if needed.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 9b97747 2026-12-29 Notes: 0.3.0 released · 12 uncommitted
**Last log entry:** 2026-12-29 14:58 · main@9b97747 · Cloud: removed storage is started again, copies can be removed (cloud delete + button); 0.3.1 built, not committed
<!-- auto:end -->
