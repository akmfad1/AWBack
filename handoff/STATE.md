# State
Updated: 2026-12-27 · by: Claude Opus 5.6

## Active task
Version 0.1.0 of the CLI is written and works in a VM. It has not yet been tried on the real PC.
All commands exist: backup, schedule, list, verify, compact, disks, restore, usb. No GUI (user's choice).

## Done recently
- Backup, damaged-image refusal, erase guards and content/ACL/link checks pass in `test/e2e.ps1`.
- In VMware: USB media booted, partition and whole-disk restore worked, the restored disk booted alone as C:.
- Fixed link targets being rewritten on restore (I-001).
- Restored the missing `.cargo/config.toml` (static CRT); a clean build and the unit test pass with it.

## Next steps
1. User connects an external disk (C uses about 467 GB; NTFS or exFAT) and a USB stick, runs `wimback disks`, then
   `usb --disk N` and `backup --to E:\Backup`.
2. Boot the PC from the stick and check that it starts and finds the image; stop before typing ERASE.
3. Measure the time of the first real backup, then run `schedule`.

## Untested / needs the user
- A real Windows 11 image: the VM test system was WinPE, not Windows 11.
- A real USB stick, and Secure Boot with the installed ADK WinPE (build 17763, 2018). If it does not boot, use a newer ADK.
- `schedule` was never run. Task Scheduler limits the command line to 261 characters, so keep paths short.
- `test/e2e.ps1` in a normal elevated window: 4 boot/registry checks failed inside the Claude app (N-001).
- First backup speed: Defender scans every file read (365 MB / 9.6k files took 10 s cold, 2.5 s warm).
- Private GitHub repo: `akmfad1/wimback`, branch `main`. `dist/wimback.exe` is not in git; build it and copy it to `dist`.
- Keep Acronis until a real restore has been proven.

<!-- auto:begin (handoff.py sync) -->
**Open issues:** none
**Last log entry:** 2026-12-27 21:10 · Private GitHub repo, .cargo/config.toml restored
<!-- auto:end -->
