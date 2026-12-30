# Notes (gotchas, lessons)
Format: `### N-NNN · date · title`, then the fact and how to apply it.

### N-001 · 2026-12-27 · reg load and bcdboot fail inside the Claude desktop app
- reg load gives 'The filename or extension is too long' and bcdboot exits 193 in processes started from the app, even elevated.
- The same reg load worked outside it: run e2e.ps1 from a normal elevated window or a scheduled task. bcdboot was a real bug, not the app (I-012).
- tags: env, test

### N-002 · 2026-12-27 · Booting the test disks in VMware
- e2e.ps1 -Bootable makes fixed VHDs = raw disk + 512-byte footer; a monolithicFlat .vmdk descriptor (RW <MB*2048> FLAT "usb.vhd" 0) lets VMware use them. firmware=efi, usb on sata0:0, src/dst on nvme0.
- vmcli MKS sendKeySequence / captureScreenshot drive it; send Enter as a separate newline a second or two after the text.
- The test system is WinPE: set 'winpe yes' in its BCD. Its final 'SYSTEMROOT (C:\Windows) differs from X:' message means the boot worked.
- tags: vm, test

### N-003 · 2026-12-27 · wimlib-imagex text output loses Persian names
- 'dir' prints ? for characters outside the console code page when piped; browse.rs uses wimlib_iterate_dir_tree of libwim-15.dll instead
- struct DirEntry in browse.rs mirrors wimlib.h 1.14.5; check it when wimlib is updated
- tags: wimlib

### N-004 · 2026-12-27 · Killing wimlib during append is safe
- tested: the older backups stay readable and verify passes; wimlib only warns about WRITE_IN_PROGRESS and the next append clears it. The GUI's cancel button relies on this
- tags: wimlib, gui

### N-005 · 2026-12-27 · Driving the GUI in a test
- copy target/debug/AWBack-gui.exe and AWBack.exe next to a wimlib folder (debug has no administrator manifest)
- set WEBVIEW2_USER_DATA_FOLDER to a temp folder and WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333, then use CDP from node
- use a made-up image named <COMPUTERNAME>-C.wim. Never send a usb job to a real disk number
- tags: gui, test

### N-006 · 2026-12-28 · GUI test over CDP: wait for the real page
- connect to the target whose url contains tauri.localhost and wait until #headline is filled; the first about:blank target is replaced and commands to it never answer
- tags: gui, test

### N-007 · 2026-12-28 · dism and other hive tools in a test from the Claude app
- register a scheduled task with RunLevel Highest from an elevated script: it runs outside the app, where dism /Mount-Image works (see N-001)
- vmcli needs full Windows paths for the .vmx, or it says the VM is offline
- manage-bde -lock fails in WinPE; reboot the VM to get a locked disk again
- tags: test, vm, bitlocker

### N-008 · 2026-12-28 · WebView2 of the window in tests
- Tauri always makes the folder ir.awback.gui in the real LOCALAPPDATA, even with WEBVIEW2_USER_DATA_FOLDER; take_over_old_data therefore looks for EBWebView in it, not for the folder
- set LOCALAPPDATA to a made-up folder too, or the test moves the real data
- one instance at a time: a second start only shows the first one, also in a test
- tags: gui, test

### N-009 · 2026-12-28 · Testing an ISO in VMware
- a cdrom-image needs a full path in the .vmx; with a relative one the VM starts without a disc and says No Media
- the lines 'Guest: Status upon boot failure' in vmware.log tell why the firmware gave up
- without boot.wim the ISO is 46 MB and still shows whether the boot manager starts (0xc000000f)
- tags: vm, test, iso

### N-010 · 2026-12-28 · Testing the recovery window in VMware without administrator
- copy winpe.wim, 'wimlib-imagex update' it with AWBack.exe, wimlib and startnet.cmd, and write the ISO with IMAPI2 from PowerShell; only dism (BitLocker packages) needs an administrator. A .wim under \Backup on the ISO is found as a backup; diskpart in startnet.cmd prepares the empty disk
- vmcli MKS sendKeyEvent takes usage*65536+7 (Enter 40, Esc 41, Right 79, Left 80, Down 81, Up 82), modifier 0; a plain usage number does nothing and gives no error
- WinPE 17763 stopped once with KERNEL_SECURITY_CHECK_FAILURE before AWBack started, with 4 virtual processors on this PC (Core Ultra 7 155H); the next start with 4 was fine, and so were all with 1. Watch for it on the real PC; a newer ADK is the first thing to try
- never press the start button of 'AWBack rescue' on the real PC in a test: it lists the real disks
- tags: test, vm, winpe

### N-011 · 2026-12-28 · A test window while the user's AWBack is open
- only one instance may run, so a test copy just wakes the user's window
- build the debug program with TAURI_CONFIG='{"identifier":"ir.awback.test"}' cargo build -p awback-gui; it then runs next to it (rest as in N-005)
- tags: gui, test

### N-012 · 2026-12-28 · Texts of the window and pictures of the README
- after changing any Persian text run 'node test/lang.mjs'; it lists texts without a translation or without the tag t
- the pictures in docs/images (fa and en, 1160x740 at 1.5) were made in headless Chrome over CDP with a made-up window.__TAURI__, so no real names are in them (the stub also needs app.getVersion, clouds, cloud_tools and cloud_copies; the cloud page is openApp('copy')); rescue-*.png come from 'AWBack rescue [--english]' with a made-up WIM, taken with PrintWindow
- the script of the pictures: shots.mjs and cdp.mjs, last used from %TEMP%\claude\s\212494187852\scratchpad\shots
- the fonts of the rescue window have no curly quotes
- tags: gui, language, docs, test

### N-013 · 2026-12-28 · Cloud copy with restic: what it sends
- idea: --after runs restic 0.20.0 on the folder of the WIM; nothing in AWBack changed. Tried only against a local repository, WIM of 404-703 MB made like AWBack does (LZX:20, append, delete --soft, optimize)
- append: restic stores only the growth of the file + 1-3 MB; unchanged file: 0; restored WIM had the same SHA-256 and passed verify
- optimize after changed versions were removed is expensive: 208 of 634 MB and 237 of 557 MB were stored again. Folder plans have --compact on by default, so for the cloud compact rarely
- the repository grows until 'forget --keep-last 1 --prune' (1239 -> 661 MB)
- restore 'latest:/C/path/of/the/folder'; plain 'latest' rebuilds C:\Users and ends with exit code 1 on its timestamp
- not tried: a real cloud, resuming after a broken connection, WinPE, a WIM of hundreds of GB
- tags: cloud, restic, retention

### N-014 · 2026-12-28 · Testing the cloud copy without a cloud
- 'rclone serve s3 DIR --addr 127.0.0.1:9100 --auth-key K,S' and 'rclone serve sftp DIR --authorized-keys PUB --user U' stand in for the storages; set ProgramData and RESTIC_CACHE_DIR to a test folder so that the real cloud.dat stays out of it
- Google sign-in: RCLONE_DRIVE_AUTH_URL and RCLONE_DRIVE_TOKEN_URL can point to a small local server; googleapis.com was not reachable from the Claude app
- restic reads the value of -o as CSV: quote the whole and double the inner quotes
- restic tries a wrong S3 key or a dead server for 15 minutes; 'cloud connect' stops it after 45 s
- a window started from node needs only one ProgramData in its environment (Git Bash adds PROGRAMDATA)
- tags: cloud, test, restic

### N-015 · 2026-12-28 · A handler set as onclick must not return false
- '(event) => test && act()' on a box around other controls returns false, which cancels every click inside it: switches and radio buttons did not change. Use braces
- tags: gui, js

### N-016 · 2026-12-28 · ArvanCloud as S3 storage
- a bucket answers only at the address of its own region; every other region says '301 Moved Permanently', which restic repeats until our limit of 45 s. An address without https:// works too
- the panel retires s3.ir-thr-at1 and s3.ir-tbz-sh1; s3.ir-central1 serves the buckets of ir-thr-at1
- to test an access key without its secret: a request with a made-up secret gives SignatureDoesNotMatch for a known key, InvalidAccessKeyId for an unknown one
- 'sizeKB' of the Arvan MCP is in bytes
- tags: cloud, s3

### N-017 · 2026-12-28 · The user's own window blocks a test copy
- only one window runs per identifier; a second one ends at once with code 0. Build the test copy with TAURI_CONFIG='{"identifier":"ir.test.awback"}', and do not close the one of the user
- wait for the start of the page before writing localStorage: findCloud saves the plans
- tags: gui, test

### N-018 · 2026-12-29 · Making a rescue USB: times, and why the boot image is written through
- real run of 2026-12-29 on a Silicon Power 8 GB (dism.log): mount 9 s, four packages 12 s, unmount with commit 29 s; 'a few minutes' is long for this PC
- written through (FILE_FLAG_WRITE_THROUGH) because the plain copy reports 272 MB as written after 0.15 s of the 0.4 s it needs on the NVMe, and much earlier on a USB disk; written through takes no longer
- to see the pages without a disk: a stand-in AWBack.exe that prints the same lines, next to the debug window (N-005); the usb job then only compares model and size with a disk that is there
- tags: usb, winpe, gui

### N-019 · 2026-12-29 · A backup that stops for seconds: Defender holds unknown exe, dll and zip files
- real run 'mypp' of 2026-12-29 (0.2.0, 21,600 files, 7.93 GB, LZX:20): 664 s reading = 12 MB/s on an NVMe that was over 90% idle, then 44 s verifying; bursts of 50-90 MB/s between stops of 4-5 s with no disk and no CPU use
- opening samples on D for the first time: text and pictures 5-10 ms, exe/dll/zip 2.5-6.5 s even at 60 KB; again 0.2 ms. During such a stop MsMpEng did 5 times its idle operations and 3.5 times its idle traffic (one clean sample), the Acronis services nothing extra. Probably its cloud check (block at first sight is on, 172 ms to the server); not proven
- a release build ran beside the first four minutes and took part of the speed; the stops went on without it
- second run of the same plan ten minutes later: 347 s instead of 664 s for reading (this run had no verify), 2 MB added; it stood still about 20% of the time instead of most of it, and while moving read only 27 MB/s, because Defender still scans every file (0.7 core, 5 GB read by it)
- not tried: an exclusion of the process wimlib-imagex.exe, which is the user's decision
- tags: performance, defender, backup

### N-020 · 2026-12-29 · A live SQL Server database in the backup: no locked-file error, no bad page in use, but SQL Server is not told about the snapshot
- real run '45' of 2026-12-29 09:02 (D:\DelphiOutPut\Exe\TimexAW to a hard disk E, LZX:20, with verify): 848 s, 13.66 GB in 1,712 files, 7.27 GB written, no error; the live database TimexAW of the instance SQL2022 (mdf 411 MB, ldf 398 MB) was in it
- the mdf taken out of the backup: all 46,957 pages in use have a right checksum. 404 pages with a wrong one are free space (PFS says not allocated), so count only allocated pages
- SQL Server logs no 'I/O is frozen' (event 3197) for our snapshots, while it does every day at 15:01, probably for Acronis: wimlib's library has no call of GatherWriterMetadata, so writers take no part. State as after a power cut, as the readmes say; safe only while mdf and ldf are on one drive
- the database was idle (1 write since the start of SQL Server), so writing during the snapshot is not covered
- speed: 200-390 MB/s for the first 20 s (large .bak), then 3-15 MB/s with stops; 8.9 GB of the folder are 346 exe files. Defender held about one full core while both disks were idle (D over 90%, queue of E at 0). Stronger evidence for N-019
- not tried: exclusion of wimlib-imagex.exe (the user's decision); opening the next files on several threads, so that Defender scans them side by side
- tags: sql, vss, backup, defender, performance

### N-021 · 2026-12-29 · Defender lets eight files through side by side: 27-50 MB/s instead of 3-8; own VSS snapshot would also tell SQL Server
- measured 2026-12-29 on exe and dll files not read lately (D:\DelphiOutPut\Exe Pooya, Soha, Nikan; live files, not a snapshot), in turns: one at a time 8.4 and 3.0 MB/s, eight at a time 50.2 and 26.5 MB/s. Defender used under 0.2 core and the disk was 99% idle, so each file waits (probably the cloud check of N-019); in run '45' it did use a full core
- not known: whether a file read ahead from the snapshot is then let through at once for wimlib; test this first
- wimlib 1.14.5 makes the snapshot without GatherWriterMetadata and BackupComplete (src/win32_vss.c), restic calls both (internal/fs/vss_windows.go). An own snapshot in Rust would give both: SQL Server takes part, and the path of the snapshot is known, so files can be read ahead. That wimlib takes a snapshot path as its source is not documented (a link to a folder is)
- an exclusion of the process can be added with Add-MpPreference -ExclusionProcess <full path>; tamper protection guards only exclusions managed by an organisation. If built: off by default, on the user's choice, removed by the uninstaller
- proposed to the user, not decided
- tags: performance, defender, vss, sql, restic

### N-022 · 2026-12-29 · Trial of an own VSS snapshot: SQL Server takes part, wimlib reads its path, files opened ahead go 2.3 to 3 times faster
- a small trial program (now src/vss.rs), run elevated from the Claude app on 2026-12-29 09:35; no crate needed, the methods are called by their number in vsbackup.h; CoInitializeSecurity with level 6 and 3 was enough for the writers
- writers: SqlServerWriter without failure; events 3197 and 3198, frozen 0.38 s, noted in msdb as copy-only, so the chain of the user's backups is untouched. TimeIran was left out: auto close, it was shut down cleanly. The whole snapshot took 4.3 s, 2.3 s of it GatherWriterMetadata
- wimlib takes \\?\GLOBALROOT\Device\HarddiskVolumeShadowCopyN\... as a source in --source-list; no link needed
- 6 groups of 12 fresh exe and dll files (216-292 MB): wimlib alone 16.9 and 26.2 s (together 11.8 MB/s); opened ahead on 8 threads (open and read 64 KB), then wimlib 6.1 and 7.4 s (35 MB/s); both at once 7.3 and 9.8 s (27 MB/s). After opening ahead wimlib needed only 0.5 s for a group: Defender remembers the files of a snapshot
- all images passed verify; TimexAW from the snapshot: 46,965 pages in use, none bad
- not tried: hundreds of thousands of files (how long Defender remembers), more than 8 threads, several drives in one set, WinPE, cancelling half-way, a database under load
- tags: vss, sql, defender, performance, wimlib

### N-023 · 2026-12-29 · Own snapshot against wimlib's: 2.5 times faster on files Defender knows; an idle SQL Server database is stored again every time
- D:\DelphiOutPut\Exe\TimexAW\Debug (507 files, 3.07 GB, live database), in turns, to C, no verify: new 10.8 and 10.0 s, 0.2.0 28.0 and 25.0 s. Names, attributes and hashes of all files were the same in both
- D:\Delphi_Source (21,611 files, 7.9 GB): 70 s; 0.2.0 had taken 664 s for reading at first and 347 s the second time, on the same morning, so not a comparison in turns
- a snapshot that SQL Server takes part in changes the mdf and ldf even if nobody uses the database (a new hash at every new run, none at wimlib's own snapshot). wimlib stores whole files once, so every backup holds the database anew: 115 MB for the 809 MB of TimexAW. The daily Acronis job does the same to the files
- freezing all 15 databases of C and D together took 0.9 s; a folder on two drives is one moment
- tags: vss, sql, performance, defender

### N-024 · 2026-12-29 · The window showed no backups after a test: its data was in the private folder of the Claude app
- 2026-12-29 09:57: opened from Windows, the installed window had an empty list; no backup file was lost. The list was only in %LOCALAPPDATA%\Packages\Claude_*\LocalCache\Local\ir.awback.gui, last written at 09:49:49, when e2e-folders.ps1 let AWBack-gui show its message
- cause, not proven: programs started from the Claude app write new files of AppData there while they delete the old ones in the real folder; that message window opened the real list and did so
- fix: outside the Claude app (its Terminal panel is outside), with the window closed, the folder 'Local Storage\leveldb' was copied back; the data before it is in %LOCALAPPDATA%\ir.awback.gui\leveldb-before-restore-100152
- e2e-folders.ps1 now gives the window a folder of its own (LOCALAPPDATA and WEBVIEW2_USER_DATA_FOLDER); run so on 2026-12-30, 46/46
- from the Claude app both folders look like one; look from the Terminal panel to see the real one
- tags: gui, test, data

### N-025 · 2026-12-29 · Plan '45' again with the own snapshot: 342 s instead of 848; now the check of the file takes most of it
- 2026-12-29 10:03, from the window, as a second version in the same file on the hard disk E: reading and storing 80 s (809 s in the morning), check about 260 s (40 s in the morning, when the file had just been written and was probably still in memory); 116 MB added, the database
- not a fair comparison: data already in the file was not compressed and written again; see N-026 for a new file
- the check read E at 30 MB/s in pieces of 6-29 KB, one after the other. The cause is the USB 2 link of E, not the small pieces (N-026)
- tags: performance, verify, vss

### N-026 · 2026-12-29 · A new backup with the new build: 271 s instead of 848; the rest is the USB 2 link of drive E
- 2026-12-29 10:09, plan '45new', same folder as '45' into a new file on E, from the window: storing 247 s (809 s), check 22 s (39 s; both times the file was still in memory). 7.27 GB written, as in the morning. Compared with version 2 of '45': 1927 entries, only the mdf and ldf differ; TimexAW 46,965 pages in use, 0 bad
- Defender scanned everything again (about 8 cores for the first 75 s) although it had seen the files at 09:02 and 10:03: a new snapshot counts as new files. After that it was idle and E set the pace, about 30 MB/s written, idle 1%
- drive E (WD30PURX in a USB case, 174c:55aa, UAS) runs at high speed (USB 2) though the device can do USB 3 (IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2). Read without cache: 43 MB/s in pieces of 8 MB, 35 MB/s in pieces of 32 KB
- so reading the file ahead for the check would gain at most a fifth here: not built. Another port or cable for E gains more
- tags: performance, usb, defender, vss

### N-027 · 2026-12-29 · The recovery disk in VMware again: what went wrong in the test itself, and a kernel dump of WinPE
- the program goes into boot.wim with 'wimlib-imagex update' reading its commands from stdin: Git Bash does not convert /c/... paths there, so use C:/...; do not hide its errors, or the old program is tested again. Paths inside the image as arguments need MSYS_NO_PATHCONV=1
- a made-up offline Windows: xcopy X:\Windows to a partition with letter W, 'reg add' another ComputerName, 'reg save HKLM\SYSTEM' into its config folder, then give the partition another letter
- after a restore to a whole disk the VM starts from that disk (bcdboot made its boot entry); take the disk out of the .vmx to start from the ISO again
- cause of a blue screen: vmrun suspend, vmss2core -W8 file.vmss file.vmem, then kd -z memory.dmp with the symbols of msdl.microsoft.com; 'dps <rsp>' shows the calls of the program
- 4 GB for the VM did not start when the PC was short of memory (MemSched); 2 GB are enough
- tags: test, vm, winpe

### N-028 · 2026-12-29 · A backup stopped while it is added to an existing file does no harm; it only leaves its space until the next optimize
- tried with wimlib-imagex 1.14.5: append killed after 20 MB, then verify: the earlier version is right, with a warning about WIM_HDR_FLAG_WRITE_IN_PROGRESS; the next append works and clears the flag
- the 20 MB stay in the file until 'optimize'. A first backup that is stopped leaves only NAME.wim.partial, which the window of the recovery disk removes
- tags: wimlib, cancel, rescue

### N-029 · 2026-12-29 · Drawing the rescue window for every line of progress slowed the backup in the VM; pictures of the window for the READMEs
- during Running only the timer draws, once a second when a percentage is known. Same backup, one after the other: window 79 s, console 103 s; times in the VM differ widely with the load of the PC, so compare only runs next to each other
- pictures: made-up PC-C.wim in a folder given a letter with subst (from PowerShell; Git Bash turns 'subst P: /d' into D:/), started with CreateNoWindow; with -WindowStyle Hidden the pictures are black
- tags: rescue, performance, test

### N-030 · 2026-12-29 · Testing the recovery disk from WinRE in VMware
- one confirmation of the administrator is enough: an elevated script registers a scheduled task that makes the ISO and runs e2e.ps1; bcdboot and reg load work in it
- uefi.secureBoot.enabled = "TRUE" in the .vmx tests Secure Boot; two machines cannot be started at the same moment ('The operation was canceled')
- keys go in with 'vmcli MKS sendKeyEvent <HID code * 65536 + 7> 0 <vmx>' (81 down, 82 up, 40 Enter), text with sendKeySequence; the list of the rescue window wraps around, so count the steps
- a trial ISO without administrator: a folder and IMAPI2FS from PowerShell
- a locked disk for the test: a VHD with 'manage-bde -on X: -RecoveryPassword -UsedSpaceOnly'. 'manage-bde -status' in WinRE says that there are no volumes when none is encrypted; that is no fault
- e2e.ps1 without -Bootable needs bootstr.dll in its small Windows, or bcdboot fails
- a single disk has to be nvme0:0; as nvme0:1 alone the restored system stops with INACCESSIBLE_BOOT_DEVICE
- tags: test, vm, winre

### N-031 · 2026-12-29 · First backup of the whole drive C: in the first 9 minutes Defender sets the pace, drive E is idle
- 2026-12-29 16:52, new file on E (AK1NUC-NUC2Win.wim), measured 16:59-17:02 while it ran: MsMpEng 8.1-8.7 of 22 cores, whole CPU about 52%, C/D idle 77-80%, E idle 95-99%, 13 MB written by wimlib so far
- the files opened ahead (D-032, 8 threads) went at about 590 a second, 7.5 GB read, 486,000 reads; that is about 14 ms of Defender CPU per file. wimlib itself read about 200 very small files a second (0.3 KB on average)
- no scheduled Defender scan was running: the load comes from the backup
- 17:10, after 18 minutes: 941,000 reads and 11.7 GB by the files opened ahead, but wimlib had only done 201,000 reads and written 21 MB; it read 163-210 files a second all the time, about 5 ms each, although a file opened before should take 0.2 ms (N-019). Open question: is its order another one than that of the walk (small files first?), or does Defender hold it up because it is fully busy
- the user wants to cancel it and run Acronis on the same source and target to compare; total time of this backup not known
- tags: performance, defender, backup

### N-032 · 2026-12-29 · EFI and Recovery partitions at restore; testing the page with a stand-in backend
- the backup holds drive C only. One partition: EFI and Recovery of the disk stay, bcdboot writes the boot files anew. Whole disk: a new EFI of 260 MB, MSR and one Windows partition over the rest; no Recovery partition, so 'Reset this PC' and automatic repair are missing, Windows itself does not need it. On the user's PC D is on the same disk as C and would be erased by a whole-disk restore
- the page can be tried without a build: copy gui/ui, add a script before lang.js that sets window.__TAURI__ and localStorage.plans, serve it with python -m http.server, then call start() and send lines of wimlib to the 'job' listener
- tags: restore, recovery, gui, test

### N-033 · 2026-12-29 · Why Defender is quiet with Acronis, and what others found (web, 2026-12-29)
- measured: MsMpEng 8-9 cores during AWBack, 0 to 0.2 % of the CPU during Acronis (start 17:12). But Acronis too had written nothing to E by 17:21: 9 minutes of 'Calculating the data size', one core, about 1.1 GB read from the SSD. It began to write at about 17:24, after 11.5 minutes
- Acronis while writing (17:24-17:25): 42 MB/s onto E, which is then 99.8 % busy; 103 MB/s read from the SSD, one core, whole CPU 11 %, Defender 0. So E is its limit. wimlib wrote about 30 MB/s onto the same busy disk (N-026): perhaps smaller writes, not looked into. Total time and size of the Acronis backup not known yet
- a disk image takes the sectors in use, not files (Acronis documentation ATI2025/13778); reading a volume directly passes by the monitoring of the file system (MITRE T1006). That this is why Defender is quiet is our conclusion; no source says it of Defender and Acronis
- the same trouble elsewhere: restic, 4 GB unchanged, 2.5 min with Defender and 10 s without (forum.restic.net/t/925). There an exclusion of the process restic.exe helped, one of a folder did not
- a process exclusion leaves out the files that the process opens, not the program itself; Microsoft calls every exclusion a gap in the protection
- wimlib: its release notes do not mention antivirus or the order of reading; since 1.9.0 it sometimes opens files by inode number
- in Acronis, choosing C alone takes EFI and Recovery along: both lists show 475.7 GB
- ways for AWBack: 1. find out with a folder of many small files why wimlib needs 5 ms for each (order, or Defender fully busy); 2. exclusion of the process, only if the user wants it; 3. own reading of blocks: rejected in D-001
- tags: performance, defender, acronis, wimlib

### N-034 · 2026-12-29 · wimlib and Acronis writing onto E; ideas for more speed
- Acronis writes in pieces of 3.8 MB and gets 42 MB/s onto E (99.8 % busy), wimlib got about 30 (N-026). wimlib makes 85,000 write calls for 172 MB, about 2 KB each; what reaches the disk after the cache of Windows is not measured
- tried with E free, 17:46, 480 MB of random data each: 8 KB through the cache 39.3 MB/s, 4 MB direct 41.4, 4 MB through the cache 41.0, 1 MB direct 41.0. So the size of the pieces does not matter: nothing to build there. The 30 MB/s of N-026 are not explained; measure E again in the next run
- 40 to 42 MB/s is all that E gives on its USB 2 link; Acronis reaches it. Only a USB 3 port or cable, or fewer bytes (compression), makes it faster
- Acronis cancelled at 17:45 with 51.8 GB written (33 minutes after its start); started again at 17:46 it keeps the file and calculates again
- tags: performance, usb, acronis, wimlib

### N-035 · 2026-12-29 · Acronis started again after a cancel: calculates 10.5 minutes, then reads what is already stored at 1 GB/s and writes almost nothing
- 2026-12-29: cancelled at 17:45 with 51.8 GB in the file; started again 17:46, first movement 17:56:30; then 1,000 to 1,100 MB/s from the SSD and 4 to 10 MB/s onto E; 136 GB read by 17:59:24, 1.1 GB written; there it came to new data and slowed down to the pace of E. So it does not go on at a remembered place: it reads everything again and leaves out what the file already has. Defender 0
- AWBack does the same for a backup that is added to a finished file (D-002), but not after a cancelled first backup: a WIM gets its list of contents only at the end, so NAME.wim.partial cannot be used and is written anew (N-028)
- idea, not looked into: save the first backup of a drive in several parts that are each finished, so that a cancel or a power cut loses only the last one
- tags: acronis, cancel, performance

### N-036 · 2026-12-29 · Acronis, whole drive C onto E: 185.35 GB, 89 minutes without the cancel; the figures AWBack is measured against
- 2026-12-29, EFI, Recovery and C, low priority; its log: 'Operation has succeeded' at 18:55:27
- file 'E:\My partitions.tibx': 199,020,916,736 bytes = 185.35 GB, 43 % of the 428.7 GB read in the second run (AWBack counts 428 GB for the same drive)
- first run 17:12:19 to 17:45:56, cancelled with 51.8 GB; second run 17:46:19 to 18:55:25 = 69 minutes. From the first start to the end 103 minutes
- reckoned for one run without the cancel: 11.5 minutes of calculating + 22 + 56 minutes of writing = about 89 minutes
- E took 40 to 43 MB/s from beginning to end; Defender about 0; whole CPU about 12 %. My forecast at 18:18 (19:20 to 20:00) was too late: the rest compressed better than the part before it
- not known: whether the file can be restored; it was not validated
- tags: performance, acronis, backup

### N-037 · 2026-12-29 · Whole drive C with AWBack and both programs excluded in Defender: course of the run, two slow stretches; how to check an exclusion
- 2026-12-29, build of 17:43 (0.3.1 with D-035), plan NUC2Win, C to E:\WinBackUP\AK1NUC-NUC2Win.wim, LZX:20, no check at the end. Start 19:36:34, E at full speed (41 MB/s, 99 % busy) from about 19:38:30, two minutes after the start; Acronis needed 11.5
- written: 5.4 GB at 19:40, 16.8 at 19:50, 43.8 at 20:01, 62.1 at 20:11, 72.2 at 20:15 with 139 of 413 GB done (34 %). Defender about 0.1 core, whole CPU 14 to 25 %
- slow: 19:41 to 19:50 E got 1 to 29 MB/s, 20:07 to 20:10 4 to 11 MB/s; neither Defender nor the SSD was busy then. Probably many small files, which wimlib reads one after the other; not proven. Acronis had no such stretch
- forecast at 20:15: end 21:05 to 21:30 (90 to 115 minutes, Acronis 89), 200 to 215 GB (Acronis 185.35)
- the final figures: last line of C:\ProgramData\AWBack\AWBack.log (seconds, data, added) and the size of the file on E
- to check an exclusion without administrator before a long run: let the excluded wimlib-imagex.exe capture about 600 files that nobody has opened today (packages in a node_modules under D:\NextJS_Source): over 900 files a second it works, under 100 it does not. Set and removed exclusions are events 5007 in 'Microsoft-Windows-Windows Defender/Operational'; Get-MpPreference shows them only to an administrator
- the new progress page was seen by the user in the real window at 33 %: time line, speed and chart are right
- tags: performance, defender, backup, test

### N-038 · 2026-12-29 · First complete backup of the whole drive C: 175.72 GB in 87 minutes, against 185.35 GB and about 89 minutes of Acronis
- 2026-12-29, installed build with I-015, plan NUC2Win, C to E:\WinBackUP\AK1NUC-NUC2Win.wim, both programs excluded in Defender. Image of 21:24:08, end 22:51:04; log: OK, 5215 s, data 446085576724, added 188680542508
- 188,680,542,508 bytes = 175.72 GB, 42 % of 415.45 GB; 2,302,356 files, 539,212 folders; about 36 MB/s written on average
- Acronis (N-036) also has EFI and Recovery in its file, and its 89 minutes are reckoned without the cancel
- looked at: the file list reads, the registry files and boot files are in it, ntoskrnl.exe and winload.efi taken out of it are the same as those of the running Windows (SHA-1). Not done: a check of the whole file (wimlib verify), a restore
- tags: performance, acronis, backup

### N-039 · 2026-12-29 · Unreadable files (I-016): why the files are read again, what is not covered, how to make such a file for a test
- wimlib writes names to a pipe with ? for every letter that is not ASCII, so its message cannot be used to find a Persian file; it also names only the first bad file
- not covered, the backup fails as before: a bad file that an administrator may not open; the same path in two folders of one backup; no snapshot of our own (wimlib makes it); a second kind of failure in the second run
- cost: a run with such a file takes the first try, one reading of all files and a whole second try, every time, until the file is excluded in the plan (one folder or a drive) or repaired
- test without administrator: File::lock on a second handle makes reading fail (unit test in vss.rs). In a snapshot locks are gone: make a placeholder without a provider with cldapi.dll (CfRegisterSyncRoot with hydration FULL and population ALWAYS_FULL, CfCreatePlaceholders); reading it in the snapshot gives c000cf0c as in I-015, and it is not in SyncRootManager, so online_only does not see it. CfUnregisterSyncRoot afterwards
- tags: backup, wimlib, reliability, test

### N-040 · 2026-12-30 · With both programs excluded in Defender, opening files ahead still helps: 41 % less time with small files, 25 % with larger ones
- 2026-12-30, installed 0.3.2 against the same code without that step, both with the excluded wimlib-imagex.exe; folder on C to a new file on C (SSD), LZX:20, no check, a new snapshot for each run, order A B B A A B; seconds of wimlib
- .rustup, 50,000 files, 3.7 GB: 15.5, 15.3, 15.9 ahead; 25.9, 27.1, 26.3 without. Microsoft Visual Studio, 15,500 files, 3.1 GB: 11.4, 12.5, 12.1 ahead; 16.5, 15.2, 16.4 without
- costs 15 and 7 s of processor time in all; Defender 2 to 5 s in every run. Probable cause, not proven: 16 threads bring the first 64 KB of each file into memory, while wimlib alone reads one file after the other
- on E (USB 2, 41 MB/s) less is gained: without the step the small files already came to 43 MB/s of output. Not measured there, nor 8 threads against 16
- way of measuring: a copy of the program without the step, with a junction `wimlib` to the installed folder; needs an administrator
- tags: performance, defender, vss, wimlib
