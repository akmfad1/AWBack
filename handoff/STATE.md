# State
Updated: 2026-12-29 · by: Claude Opus 5.6

## Active task
Recovery disk with Restore and Back up, and the user goes to the file himself (D-033, I-010): built, tried in a VM, committed and pushed.
The installed copy (`C:\Program Files\AWBack`) is this build since 2026-12-29 11:43 (same hash as `target\release`); `dist` holds 0.2.0 as released.
The user makes the rescue USB again and tries it on a real computer: wait for what comes of it.
Newest release is 0.2.0; a 0.2.1 is not made.

## Done recently (2026-12-29)
- D-033 in WinPE 17763: backup (new file, second version, cancel), folder pages, refusals, restore to an empty disk that then started.
  Unit tests 19/19, clippy clean, 431 texts translated. Notes N-027 to N-029.
- D-032 own VSS snapshot, files opened ahead (N-023). Progress of the USB and the cloud copy (I-008, I-009). Box of all drives (D-031).

## Next steps
1. Waiting for the user's answer: check of the whole file not after every backup but, say, weekly (N-025; now only on or off, `set-verify`);
   exclusion in Defender (advice: no, the USB 2 link of E sets the pace, N-026).
2. Drive E runs at USB 2 speed: the user tries another port or cable. Then the first backup of the whole drive C (about 470 GB, NTFS or exFAT).
3. The project folder has its new name `AWBack`: save each schedule again in the window (tasks hold the full path); path in the `projects` registry.
4. Daily folder backup like in Acronis (7 days, 15:01).
5. Introduction for amirweb.me: a draft in the site's panel, published by the user after a tested restore; a new release changes its link and SHA-256.
   Local copy `docs/blog/awback-intro.md`, not in git. The home pictures of the READMEs still show the old box of drives.

## Left out on purpose
Splitting, incremental chains, nonstop, mobile. On the recovery disk: backups of folders, a new folder, network shares (D-033).
On request only: runs while nobody is signed in, delay of missed runs, all hidden files left out, e-mail.

## Untested / needs the user
- Recovery disk: the new pages from a real USB stick, with the mouse, on a 4K screen, in English in WinPE, unlocking BitLocker, a damaged backup
  (must end on the failure page with nothing erased). Secure Boot with the ADK of 2018; if it does not start, use a newer ADK.
- `test/e2e-folders.ps1` since N-024 (close the window first; afterwards the list N1, mypp, 45 must still be there) and `test/e2e.ps1` since `lib.rs`:
  both need an administrator, the second one outside the Claude app (N-001, N-007).
- D-032 with hundreds of thousands of files, a source on a hard disk, cancelling half-way.
- Cloud: a real server, Google Drive, a file of hundreds of GB, a scheduled run that sends.
- Window: cancel, schedule, shutdown after a backup, ISO; `--shutdown` for real; logon and lock triggers.
- A run killed half-way (power cut) leaves no line in the log, and `--after` does not run.
- A SQL Server copy was checked page by page (N-020), not attached with DBCC CHECKDB.
- A real Windows 11 image in the VM (it was WinPE). Keep Acronis until a real restore has been proven.
- Public repo `akmfad1/AWBack`, MIT; `dist` is not in git. Drive D is nearly full: `CARGO_TARGET_DIR` on C if needed.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Git:** main · 8647ac3 2026-12-29 Test window with its own data; notes on the first real runs · 16 uncommitted
**Last log entry:** 2026-12-29 11:43 · main@8647ac3 · Recovery disk: restore and backup, the user chooses the file (D-033); blue screen of WinPE found (I-010)
<!-- auto:end -->
