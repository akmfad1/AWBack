# Issues
Format: `### I-NNN · date · open|fixed · title`, then symptom / cause / tried / fix / commit.

### I-001 · 2026-12-27 · fixed · Restored links pointed to the WinPE drive letter
- symptom: symlinks to E:\... became Z:\... after a restore to Z:
- cause: wimlib fixes absolute links (rpfix) by default when a whole volume is captured
- impact: links such as C:\Users\All Users would break in the restored Windows
- tags: wimlib, restore
- fix (2026-12-27): --norpfix on capture, append and apply; e2e compares link targets, VM restore confirmed them

### I-002 · 2026-12-28 · fixed · Failures before the capture are not in AWBack.log
- symptom: a scheduled run fails without a trace if the disk is missing, the folder is gone or the source is not NTFS (found by reading, not reproduced)
- cause: backup() returns from check()? and create_dir_all()? before it opens the log; the log is only on the backup disk
- plan: also log and show a message in Windows, see 'Planned features' in STATE.md
- tags: log, schedule
- fix (2026-12-28): backup() logs every outcome, also in ProgramData\AWBack; scheduled runs show a message; e2e-folders checks both

### I-003 · 2026-12-28 · fixed · Rescue USB may not open a BitLocker backup disk
- symptom: D-010 advises BitLocker on the backup disk, but media.rs uses the plain winpe.wim without WinPE-SecureStartup
- impact: the backup could not be read during a restore; do not use BitLocker there until this is fixed and tried
- plan: add the package with dism in add_program, ask for the key in restore
- tags: bitlocker, winpe, usb
- fix (2026-12-28): usb adds WinPE-WMI and WinPE-SecureStartup with dism (boot.wim is made in TEMP, then copied); restore asks for the recovery key or password of locked drives (FVE_E_LOCKED_VOLUME) before it looks for images. Tried in a VM booted from the USB image with an XtsAes128 disk made by Windows 11.

### I-004 · 2026-12-28 · fixed · Rescue ISO did not start: Not Found
- symptom: the firmware ran the DVD boot program (Press any key...), which then ended with Not Found and the boot menu came up
- cause: efisys*.bin of Windows 11 starts \bootmgr.efi of the disc, but only one of its own generation; that of the installed WinPE add-on is from 2018
- tried: ISO9660 only, UDF only, the _EX boot file, another sector count in the boot catalogue; all failed the same way
- tags: iso, winpe
- fix (2026-12-28): make_iso puts bootmgr.efi of the running Windows (Boot\EFI) on the disc; tried in VMware up to the restore question, with and without Secure Boot

### I-005 · 2026-12-28 · fixed · e2e-folders.ps1 did not see the message window
- symptom: FAIL 'a message is shown' although the message was on the screen; it stayed open, and 'one message a day is enough' passed for the wrong reason
- cause: the title became AWBack with the English version (1e62c76), the test still looked for the Persian one
- tags: test, gui
- fix (2026-12-28): the test looks for a visible window AWBack that stays on top; the main window does not. Tried alone with a debug window, not yet in a whole elevated run

### I-006 · 2026-12-28 · fixed · Check marks of the installer were mirrored in Persian
- cause: Windows mirrors the whole component list for Persian, its pictures too
- tags: installer, rtl
- fix (2026-12-28): setup/checks-rtl.bmp (NSIS modern.bmp, each picture mirrored) is given to the list when the language is from right to left; seen in a picture

### I-007 · 2026-12-28 · fixed · Switches that are on looked blank in the dark theme
- cause: they used --solid, which is nearly white in the alarm state ('not set up'), under a white knob
- tags: gui, css
- fix (2026-12-28): on is green in every state; seen in the dark and light theme

### I-008 · 2026-12-29 · fixed · Making the rescue USB or ISO showed no progress, and its text stood below a backup
- cause: the progress was drawn only on the home page; every job wrote its title below the chosen backup
- tags: gui, usb
- fix (2026-12-29): the program names each step (formatting, WinPE, BitLocker n of 6, copy of the boot image in MiB) and the rescue page shows bar and steps while it runs; only jobs of a backup write below it. Window test 28/28 with a stand-in program; not yet with a real disk

### I-009 · 2026-12-29 · fixed · While sending to the cloud the window still said it was backing up
- also: a backup whose sending failed was called 'not made' and 'made' in one message; cancelling while sending did not say that the new backup stays
- tags: gui, cloud
- fix (2026-12-29): the title follows the step (PHASES has a third field), tidying the cloud is shown, onlyAfter() words the failure, own message for a cancelled sending

### I-010 · 2026-12-29 · fixed · WinPE of 2018 stops with APC_INDEX_MISMATCH when a folder on X: is removed with remove_dir_all
- symptom: blue screen in the VM right after choosing the drive to back up, every time, with one and with two processors
- cause: the first way of reading the offline registry copied it to a folder in TEMP and removed that with std::fs::remove_dir_all; the kernel dump shows AWBack.exe in SetFileInformationByHandle, NtSetInformationFile came back with an unbalanced APC count. X: is the RAM drive of the boot image
- tried: reg load of the copy was suspected first, wrongly; the text drawing second, wrongly
- remove_file on X: (TempFile, diskpart script) and rename on NTFS are fine there
- tags: winpe, rescue, rust
- fix (2026-12-29): src/hive.rs reads the values straight from the registry file, without a copy, a folder or reg load; the same steps in the VM then work. Do not use remove_dir_all in code that runs in WinPE

### I-011 · 2026-12-29 · fixed · The recovery disk made from WinRE stopped with 0xc000000f when Secure Boot was on
- symptom: 'Windows failed to start ... Status: 0xc000000f ... An unexpected error has occurred', without the name of a file; the same disc starts with Secure Boot off
- cause: the boot manager of a new Windows reads its signing policies from EFI\Microsoft\Boot, and they were not on the disk
- tried: a boot.wim above 1 GiB was suspected first, wrongly (a smaller one failed as well); the BCD is the same as that of the ADK; without UDF the boot manager finds no BCD at all
- tags: winre, secure boot, iso, usb
- fix (2026-12-29): media.rs copies boot.stl, *.p7b and CIPolicies\Active\*.cip of C:\Windows\Boot\EFI to EFI\Microsoft\Boot; the ISO made by the program then started in VMware with Secure Boot

### I-012 · 2026-12-29 · fixed · bcdboot failed with 'Failure when attempting to copy boot files' (exit code 193) after restoring an older Windows
- symptom: the files are restored, but the disk does not start; on this PC and in WinRE 26100
- cause: a bcdboot since 2024 takes the boot files signed in 2023 (Windows\Boot\EFI_EX) if the computer is ready for them; a Windows without that folder makes it fail
- tried: N-001 blamed the Claude app; it is the same in a scheduled task outside of it
- tags: restore, bcdboot, secure boot
- fix (2026-12-29): restore.rs tries again with /offline, which takes the files that the restored Windows has; the first error is shown if that fails too. e2e.ps1 24/24, and a whole disk restored in WinRE

### I-013 · 2026-12-29 · fixed · Copies deleted by hand in the storage: the window showed restic 'repository does not exist' (exit 10) for ever
- fix (2026-12-29): restic exit 10 means an empty list; send runs init again first. Tried with a local repository through copies_in, create_if_gone and remove

### I-014 · 2026-12-29 · fixed · A backup of the whole drive C still writes next to nothing in the first 13 minutes, although files are opened ahead (D-035)
- seen 2026-12-29 18:58, the installed build of 17:43: 848,000 files opened by 19:11:45 at about 1,000 a second, wimlib only 126 to 330 reads a second and 20 MB written, E idle 99 %; Defender 8 to 14.5 cores, whole CPU up to 89 %
- cause: Defender forgets. Small files in the snapshot that were opened ahead minutes before took 14 ms again (97 of 100), 0.15 ms at once afterwards and still 30 s later. The drive has about 2.7 million files, 690,000 of them up to 700 bytes, so everything opened ahead is forgotten before wimlib comes to it
- how long it remembers: after 40 and 80 s still 98 to 100 of 100 files, longer not measured (the test was ended for the cancel); minutes later nearly none. Opening by file number, as wimlib does, uses the same memory as opening by path
- 19:15:41: 1,032,000 files opened, wimlib 19 MB written after 17.5 minutes; the user cancels it
- ways: a) open ahead only about a minute before wimlib, in exactly its order (files without a place on the disk by their number, byte by byte); Defender still has to see all 2.7 million files, 45 minutes at 14 cores. b) exclusion in Defender for AWBack.exe and wimlib-imagex.exe, the user's decision. c) reading blocks (rejected in D-001)
- tried: exclusion of both programs in Defender by their full path under C:\Program Files\AWBack (set by the user 19:17:19 and 19:17:25, seen as events 5007; backup from 19:17:34). It works for AWBack.exe: 2,300 to 4,100 files a second with Defender at 0.1 to 1 core. It does not work for wimlib-imagex.exe: still 200 reads a second, 8 MB written after 6 minutes, Defender 1 to 1.4 cores
- the same without the backup: 1,250 to 1,330 unseen files of a node_modules, excluded wimlib 66 and 40 files a second with 40 and 67 s of Defender CPU, an ordinary copy of it 62 and 50 with 41 and 53 s. No hard link. Why is not known: perhaps the way wimlib opens (NtOpenFile, backup intent), perhaps the process
- trial (examples/defender.rs, 600 unseen files each, debug build): without an exclusion 82 to 99 files a second in all ways. With an exclusion for the trial program (19:29:02): capture inside it through libwim-15.dll 1,859 and 1,667 a second, plain reading 2,415 and 2,370, opened as wimlib does 2,630 and 3,206, Defender 0.2 to 0.6 s; wimlib-imagex.exe started beside it, not excluded, 66 and 96. The images made by the DLL pass verify
- 19:32, 90 s after an exclusion for dist/wimlib/wimlib-imagex.exe was set alone: 2,169 and 904 files a second, Defender 0.1 s. So it does work for wimlib-imagex.exe, and nothing has to be rewritten. At 19:17 it was set 6 s after the first one and had no effect for minutes; probably Defender missed the second change. Set both in one command and test before a long run
- the whole drive C with both excluded in one command (19:35:51, checked with 600 unseen files before the start), backup from 19:36:34: at 19:40:25 4.79 GB written, E at 41 MB/s and 99 % busy, Defender 0 to 0.3 cores, whole CPU 25 %. So E is the limit now, as with Acronis; without the exclusion it was 19 MB after 17 minutes
- both programs have to be excluded: AWBack.exe alone leaves wimlib slow, wimlib alone leaves Defender busy with the files opened ahead
- tried: D-035 (order of wimlib, 16 threads). Right for folders of 10,000 to 17,000 files, wrong for a whole drive; it also makes the PC slower (Defender 14 cores)
- tags: performance, defender, vss, wimlib
- fix (2026-12-29): Both programs excluded in Defender in one command (N-037); the whole drive C then took 5,215 s = 87 minutes (N-038). Without the exclusion it is still slow: the switch for it is proposed in STATE

### I-015 · 2026-12-29 · fixed · The backup of the whole drive C failed after 91 minutes: one file could not be read, and everything was lost
- 2026-12-29 19:36:34 to 21:07:21, log: 'NUC2Win: FAILED: wimlib capture failed (exit code: 50)'. 50 is 'Could not read data from a file' (asked libwim itself)
- 200.9 GB were written, E at 41 MB/s all the time from 20:12 on; the end was near. Nothing is left of it on E: no .wim and no .partial
- no error of a disk, of NTFS or of volsnap in the System log at that time, so neither a lost snapshot nor a bad place on the SSD is seen there
- the file, from the message in the window: C:\Users\Amir\CrossDevice\Amir's S23 FE\storage\Android\media\app.rbmain.a\Rubika\Rubika Images\IMG_20261222_133917_489.jpg, status c000cf0c 'The cloud operation is not supported on a read-only volume'
- cause: files that are only online (here of the phone, through Phone Link). They have a size but no content on the disk, attribute 0x400000 (RECALL_ON_DATA_ACCESS), and cannot be fetched for a snapshot. OneDrive files that are only online are the same kind (not tried). wimlib has no option to skip a file that cannot be read
- whole C looked through by attribute (2.67 million files): 6,595 such files, 15.3 GB, all in that one folder
- change 2026-12-29 21:18, not committed: `online_only` in backup.rs takes the cloud folders of all users from HKLM\...\Explorer\SyncRootManager, looks for such files in the snapshot and puts them on wimlib's exclusion list; a folder with nothing else becomes one path (here 11 paths in 0.05 s). A WARNING line gives the number. With several folders, a path that also exists in another one is not left out, so that nothing is missing silently
- checked: the list on the live drive, wimlib with such paths (apostrophe, Persian name). NOT checked: the attribute as seen through a snapshot (needs an administrator); do that with a backup of C:\Users\Amir\CrossDevice before the long run
- left: put the last lines of wimlib into the log; do not let any other unreadable file end a backup of hours (leave it out and say so), see also N-035. Many single online files between local ones would make a long list, which wimlib compares with every file: speed not measured
- tags: backup, wimlib, reliability
- fix (2026-12-29): online_only in backup.rs leaves out files that are only online. Tried with a real snapshot 21:21: backup of C:\Users\Amir\CrossDevice OK in 4 s, its 16 local files are in it, none of the 6,595. The whole drive C not run again yet; any other unreadable file: I-016
- commit: cdb9ada

### I-016 · 2026-12-29 · fixed · Any file that wimlib cannot read still ends a backup of hours, and its name is not in the log
- seen with I-015: 91 minutes lost for one file; files that are only online are solved, any other cause (bad place on the disk, locked by a driver) is not
- to do: put the last lines of wimlib into AWBack.log; leave the file out and say so instead of failing. wimlib has no option for it; see also N-035
- many single online files between local ones make a long exclusion list, which wimlib compares with every file: speed not measured
- tags: backup, wimlib, reliability
- fix (2026-12-29): After exit code 47 or 50 of wimlib, vss::unreadable reads all files of the same snapshot, the ones that fail go onto the exclusion list and wimlib starts again once. Output, log (', left out N: paths', the first 5) and window name them; the last 5 messages of wimlib are in the error and so in the log. Tried with real snapshots 2026-12-29 23:29: new file, append, two folders. Limits: N-039
