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
