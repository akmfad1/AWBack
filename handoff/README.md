<!-- handoff: lang=en format=1 -->
# AWBack — handoff

Shared, model-neutral memory of the work on this project. Any AI agent or person continuing the work starts here.

## Read order (keep it cheap)
1. This file, then `STATE.md` (current state). That is enough to start.
2. Look up details only when needed: `python ~/.claude/skills/handoff/handoff.py find <term>` or `show I-012`, or grep `handoff/` for an ID.
   Do not read ISSUES/DECISIONS/NOTES/log whole.
3. Project rules: `CLAUDE.md` / `AGENTS.md` / docs listed below.

## Project
Personal Rust CLI (Windows x64) replacing Acronis True Image: live VSS backup of a drive into one deduplicated WIM file,
and restore from a WinPE USB disk (one partition, or a whole GPT disk) including boot files. It drives `wimlib-imagex.exe`
(1.14.5, bundled in `dist/wimlib`), diskpart, bcdboot, reg and schtasks. UEFI/GPT only. CLI output is English because
the WinPE console cannot show Persian. Modules: `lib` (CLI), `backup`, `restore`, `rescue` (window of the recovery disk in Persian or English,
drawn by `canvas`; `AWBack rescue`), `media` (USB, ISO), `disk` (Win32), `hive` (registry file of a Windows that is not running), `vss`, `wim`
(wimlib-imagex), `cloud` (second copy through restic and rclone), `browse` (file tree through libwim-15.dll). `gui/` is the window, Persian by default and English on choice (texts: `gui/ui/lang.js`; Tauri 2, plain HTML/CSS/JS in
`gui/ui`, no npm): it reads through the library and runs `AWBack.exe` for every long or changing job. WinPE gets only the CLI.

## Build / test / run
- Build: `cargo build --release --workspace`, then copy `AWBack.exe` and `AWBack-gui.exe` from `target\release` to `dist`. The CRT is linked statically
  (`.cargo/config.toml`); WinPE needs that.
- Installer: `makensis setup\AWBack.nsi` (after the copy to `dist`) writes `dist\AWBack-setup.exe`; makensis is in `%LOCALAPPDATA%\tauri\NSIS`
- Release: raise the version in both `Cargo.toml` files (the installer and the check for a new version read it), build, make the installer, push, then
  `gh release create vX.Y.Z dist/AWBack-setup.exe`; the tag must be `v` and the version
- Unit test: `cargo test --lib`; texts without a translation: `node test/lang.mjs`
- GUI without administrator: debug build, copied next to `AWBack.exe` and `wimlib` (see "Driving the GUI in a test" in NOTES).
- Folders, exclusions, retention, schedule: `test\e2e-folders.ps1 -Work <folder>`, elevated, about 40 s; works inside the Claude app.
- End to end: `test\e2e.ps1 -Work <folder>`, in a normal elevated window, on its own VHDs only (see N-001).
  `-Bootable` uses a full WinPE tree and keeps the disks for a VM boot test (about 8 minutes, 11 GB; see N-002).
- Run: `dist\AWBack.exe --help`; `usb` and `iso` use WinRE of the running Windows, else the ADK WinPE add-on (also installed on this PC).

## Key docs
- `README.md` (Persian user guide: features, backup, recovery USB and ISO, restore, limits) and `README.en.md`, the same in English

## How to update (every session that changes something)
- Bug found → `add issue`; fixed → `fix I-xxx --how ... --commit ...` (record failed attempts too).
- Decision taken with the user → `add decision` (why + rejected options).
- Gotcha that cost time → `add note`.
- End of work: rewrite `STATE.md` (state, not history), `log --title ...`, `sync`, `check`.
- Never store secrets (passwords, tokens, keys, connection strings with passwords).
