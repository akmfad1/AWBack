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
- the pictures in docs/images (fa and en, 1160x740 at 1.5) were made in headless Chrome over CDP with a made-up window.__TAURI__, so no real names are in them; rescue-*.png come from 'AWBack rescue [--english]' with a made-up WIM, taken with PrintWindow
- the fonts of the rescue window have no curly quotes
- tags: gui, language, docs, test
