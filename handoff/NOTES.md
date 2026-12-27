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
