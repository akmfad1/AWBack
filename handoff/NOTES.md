# Notes (gotchas, lessons)
Format: `### N-NNN · date · title`, then the fact and how to apply it.

### N-001 · 2026-12-27 · reg load and bcdboot fail inside the Claude desktop app
- reg load gives 'The filename or extension is too long' and bcdboot exits 193 in processes started from the app, even elevated.
- The same reg load worked outside it, and both work in WinPE. Not a AWBack bug: run e2e.ps1 from a normal elevated window.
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
