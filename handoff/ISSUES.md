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
