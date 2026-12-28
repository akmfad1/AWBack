# Notes (gotchas, lessons)
Format: `### N-NNN · date · title`, then the fact and how to apply it.

### N-001 · 2026-12-27 · reg load and bcdboot fail inside the Claude desktop app
- reg load gives 'The filename or extension is too long' and bcdboot exits 193 in processes started from the app, even elevated.
- The same reg load worked outside it, and both work in WinPE. Not a wimback bug: run e2e.ps1 from a normal elevated window.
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
- copy target/debug/wimback-gui.exe and wimback.exe next to a wimlib folder (debug has no administrator manifest)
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
