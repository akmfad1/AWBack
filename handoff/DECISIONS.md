# Decisions
Format: `### D-NNN · date · title`, then decision / why / rejected.

### D-001 · 2026-12-27 · Rust CLI around wimlib-imagex, file-based WIM
- decision: call the bundled wimlib-imagex.exe; no own image format, no GUI in v1
- why: little code, opens in 7-Zip, restores to smaller disks
- rejected: own block engine (own format, mount and restore tools; changed-block tracking needs a signed kernel driver)

### D-002 · 2026-12-27 · Backups read every file; --update-of is not used
- decision: append without --update-of
- why: it trusts timestamps, which Windows does not update for files held open (SQL Server); wimlib's docs also call it unreliable on Windows
- rejected: faster incremental runs that could silently miss changes

### D-003 · 2026-12-27 · Old backups are soft-deleted; compact is manual
- decision: delete --soft after the new backup is verified; 'compact' rewrites the file on request
- why: a rewrite needs free space as large as the image; --unsafe-compact is not crash-safe

### D-004 · 2026-12-27 · Restore sets C: in the offline registry and leaves the host's firmware alone
- decision: write DMIO:ID:+partition GUID to MountedDevices\\DosDevices\C: ; pass /nofirmwaresync to bcdboot outside WinPE
- why: a new partition has a new GUID and Windows could start with another letter; restoring to a second disk must not change this PC's boot order

### D-005 · 2026-12-27 · GUI with Tauri; recovery USB stays on the CLI
- decision: separate crate gui/ (AWBack-gui.exe, administrator manifest) in plain HTML/CSS/JS, Persian; it runs AWBack.exe for jobs. Replaces 'no GUI' of D-001
- why: the user asked for a modern, bold UI; same stack as mi-home-desktop. WinPE has no WebView2, so the tested CLI stays there
- design: the window colour is the backup status (green fresh, amber over 7 days, red problem, blue working), backups are layers
- rejected: egui/Slint for one UI in both places (weaker Persian text and look, WinPE part would need new tests)

### D-006 · 2026-12-27 · Scheduled task is made from XML
- decision: schtasks /XML with StartWhenAvailable, no battery limits, no time limit
- why: plain schtasks options skip a run missed while the PC was off, stop on battery and limit the command line to 261 characters

### D-007 · 2026-12-28 · Backups of folders are WIM images made with --source-list
- decision: backup --name N --folder P...; image <PC>-N.wim, D:\a is stored as \D\a; restore refuses it (description starts with 'Folders of'), extract is the way back
- why: the user's daily Acronis job backs up folders, not a drive; same format and tools as drive backups
- rejected: capturing the whole drive with exclusions (reads everything)
- tags: folders

### D-008 · 2026-12-28 · Path exclusions only with one root
- decision: with several folders --exclude takes names only; paths are refused
- why: wimlib applies one list to every source, relative to that source, so \Temp of one folder would silently drop \Temp of another
- tags: exclude

### D-009 · 2026-12-28 · The window keeps its backups in localStorage; tasks carry the full command line
- decision: plans live in localStorage.plans; saving a plan registers its task again, so both agree; the home page says so if they differ. No config file for the CLI
- why: least code, a task works without the window
- tags: gui, schedule

### D-010 · 2026-12-28 · Acronis features left out
- not done: incremental/differential (every version is full, data stored once, see D-002), size limit, password (WIM has none; use BitLocker on the backup disk), splitting, second copy, pre/post commands, notifications, event/nonstop/locked-only schedules, mobile, cloud
- why: not needed for the user's jobs so far; add on request
- tags: acronis

### D-011 · 2026-12-28 · Failure message through WTSSendMessage, once a day
- decision: scheduled runs carry --notify; WTSSendMessageW without waiting; skipped if the last run of the backup failed on the same day
- why: a MessageBox keeps the task running, and Task Scheduler then skips the next runs; an hourly schedule without its disk would pile up messages
- rejected: toast (needs an app id and a shortcut)
- tags: notify, schedule

### D-012 · 2026-12-28 · Size limit frees space before it removes backups
- decision: while over --max-size: compact, then remove the oldest, repeat; stops if compact fails; the newest (and the first with --keep-first) stay
- why: if there is no room for the rewrite, removing backups would lose versions on each run without making the file smaller
- tags: retention

### D-013 · 2026-12-28 · Event schedules replace the times and run once a day
- decision: schedule --on connect|logon|lock instead of --time; the task passes --if-due, which quietly does nothing without the backup disk or after a good backup of today
- why: a connected disk is mostly not the backup disk, and lock happens many times a day; mixing with times would need the task to know which trigger fired
- connect = event 1006 of Microsoft-Windows-Partition/Diagnostic with Capacity != 0 (0 means removed), 30 s delay
- cost: a disk that is never connected gives no message; the window turns amber after 7 days
- replaces that part of D-010
- tags: schedule, acronis

### D-014 · 2026-12-28 · --before stops the backup on failure, --after always runs
- decision: a failed --before means no backup; --after runs also after a failure, so that it can start again what --before stopped; a failed --after is reported as FAILED, but the day counts as done
- the command itself is not written to the logs because it can hold a password; only its exit code is
- cancel in the window kills the program, so --after does not run then
- tags: commands, acronis

### D-015 · 2026-12-28 · Window redrawn after Prism; the accent, not the whole window, is the status
- decision: neutral sheet and glass sidebar, dark or light as Windows is set; the accent and the halo carry the status colours. Plain CSS as before, no React
- colours, glass and controls come from Prism Download Manager (MIT, gui/ui/prism-license.txt); the sidebar with small charts, tabs and status bar follow the layout of Argus, without its code (AGPL)
- the main button is neutral when the status is red, because a red button looks dangerous
- the speed chart covers the whole phase: wimlib counts in whole GiB for large backups
- replaces the design part of D-005
- tags: gui

### D-016 · 2026-12-28 · Renamed from wimback to AWBack
- decision: programs AWBack.exe and AWBack-gui.exe, crates awback and awback-gui, tasks 'AWBack <id>', logs in ProgramData\AWBack, identifier ir.awback.gui, repo akmfad1/AWBack; handoff/log keeps the old name
- the window moves its old WebView2 data (ir.wimback.gui) at the first start; the folder D:\Rust_Source\wimback kept its name, because tasks hold the full path of the program and an open Claude session was in it
- tags: name

### D-017 · 2026-12-28 · Rescue ISO with the disc writer of Windows
- decision: 'AWBack iso FILE' puts the same media as the USB disk into an ISO with IMAPI2 (windows crate) and Boot\DVD\EFI\en-US\efisys_noprompt.bin of the running Windows; UEFI only, like restore
- why: oscdimg is only in the ADK Deployment Tools, which are not installed here; no extra download
- rejected: a BIOS boot entry (restore needs UEFI)
- tags: iso, winpe

### D-018 · 2026-12-28 · Settings of the program itself; start at sign-in is a task
- decision: page 'app' in the window: start next to the clock at sign-in, stay there after closing, theme, text size, days until amber. Kept in localStorage.app, but start at sign-in is the task 'AWBack' itself
- why a task: Windows does not start programs that need an administrator from the Run key. Plain schtasks options would end it after 72 hours
- single-instance plugin: two windows would overwrite each other's localStorage
- no own Windows service: Task Scheduler already is one and makes up missed runs; the limit is that the user must be signed in (InteractiveToken)
- tags: gui, schedule

### D-019 · 2026-12-28 · Failure message in a window of the program
- decision: tell() starts AWBack-gui.exe --message TEXT (message.html, look and font of the window); WTSSendMessage stays only for when the window program cannot be started. Replaces the box of D-011; once a day as before
- a running window gets the text through the single-instance plugin; a program started only for a message ends with it
- ShellExecuteW, because a child of Command inherits the output pipe and whoever reads it would wait until the message is closed
- tags: notify, gui

### D-020 · 2026-12-28 · Persian window on the recovery disk, drawn with GDI
- decision: 'AWBack rescue' (rescue.rs, canvas.rs) is started by startnet.cmd, with the text 'AWBack restore' as the fallback; four steps, arrow keys and Enter or mouse; it runs wimlib verify (can be stopped) and then 'AWBack restore --no-verify' with the ERASE words, so the restore code stays the tested one. Replaces the part of D-005 that kept WinPE on the CLI
- confirmation: a check box plus a button instead of typing ERASE C (no Persian keyboard in WinPE)
- why: the user asked for an easy boot screen. WinPE has GDI and Uniscribe but no Direct2D or WebView2; shapes are computed in canvas.rs, no new dependency
- rejected: WinPE-HTA (IE engine, 35 MB), egui/Slint (GPU or many dependencies)
- tags: gui, winpe, restore

### D-021 · 2026-12-28 · Drives can have a name too; the id is the name, or the letter without one
- decision: --name works with --source; in the window a plan has id and source, and id == source means no name of its own. Files, tasks and logs made before stay valid
- why: the user asked for it; it also allows several backups of one drive and makes rename and copy the same for drives and folders
- tags: gui, schedule

### D-022 · 2026-12-28 · move and discard as commands of the program
- move takes --from plus the options of backup and schedule for what it will be. On the same drive it renames, else it copies, verifies, makes the new task and only then deletes the old file; a failure puts everything back
- discard deletes the file (asks for DELETE) and then the task; the window asks twice. Removing a backup from the list still keeps the file
- the log of ProgramData gets the new name, the one next to the image does not
- tags: gui, schedule, acronis

### D-023 · 2026-12-28 · Automatic exclusions only for new backups
- a new drive backup starts with temp files, browser caches and *.tib(x); a new folder backup only with *.tmp, ~$*, Thumbs.db. Existing backups are never changed; node_modules stays a suggestion
- rejected: leaving out all hidden or system files (a restored Windows may not start), paths with several folders (D-008)
- tags: exclude, gui, acronis

### D-024 · 2026-12-28 · Retry and shutdown only in scheduled runs; shutdown only when nobody is there
- the window passes --retry and --shutdown only to schedule/move, so a manual run fails at once in front of the user
- --shutdown does nothing if there was input in the last 10 minutes: shutdown /t forces programs to close, and a missed run is made up just when somebody starts to work
- --compression counts only for a new file, because wimlib append has no such option; tasks run below normal priority anyway, --low-priority is for manual runs
- tags: schedule, acronis

### D-025 · 2026-12-28 · No proposal for drive C: while there is no backup
- the list starts empty and is empty again after the last one is deleted; home then shows only a headline and the button for a new backup, and of the tabs only home
- why: the proposal looked like a backup the user had made, and it could not be deleted
- a stored backup without a destination can only be that old proposal, so it is dropped when the window starts; every plan has a destination, and `plan` is undefined while there is none
- tags: gui

### D-026 · 2026-12-28 · Persian or English, chosen in the program settings; Persian is the default
- decision: Persian texts stay where they are used and are the keys of gui/ui/lang.js (tag t in app.js, text nodes in the HTML); the page starts again after a change and keeps the page and an unsaved draft in sessionStorage. The window writes the language to ProgramData\AWBack\language.txt, which failure messages, the tray menu and new recovery disks read; startnet.cmd gets 'AWBack rescue --english'. In rescue.rs each text stands in both languages (t, say!), and canvas.rs mirrors the layout
- why: the user asked for it; readable Persian code, no library, scheduled runs cannot see the localStorage of the window
- rejected: keys such as home.title, two sets of pages, switching without a new start of the page (constants with texts), a language button on the recovery disk
- README.md is Persian with a link to README.en.md; both have to be changed together
- tags: gui, winpe, language

### D-027 · 2026-12-28 · Cloud copy through restic, one storage for the computer
- decision: backup --cloud sends the finished WIM with restic (dist/cloud); S3 and SFTP directly, Google Drive through rclone. One storage per computer, connected in the program settings; each backup only turns sending on
- why: the user wanted all three kinds; restic sends only new parts, encrypts and continues after a break (N-013). The WIM goes in through stdin, so its path is not part of the copy and nothing can write to it meanwhile
- the last 2 copies of a file stay; a failed send leaves the backup good and is reported ('it was not sent to the cloud'); --retry does not repeat the backup for it
- secrets: one DPAPI blob, ProgramData\AWBack\cloud.dat, given to restic and rclone as environment; the scope at Google is drive.file
- rejected: own upload code; a sync folder (whole file each time); rclone's shared Google client (retired during 2026), so the user makes a client ID
- replaces the word cloud in D-010
- tags: cloud, restic, rclone

### D-028 · 2026-12-28 · Installer with NSIS; the cloud tools are optional downloads
- decision: setup/AWBack.nsi (Persian and English, Program Files, administrator); two unchecked options run 'AWBack cloud tools [--google]'. The window has the same download as a button, so nobody has to install again
- why: the user wanted the cloud folder (120 MB) to be optional and an option in the installer
- the versions and SHA-256 of restic and rclone are in src/cloud.rs; curl.exe and tar.exe of Windows do the work. A new version means changing address, hash and inner path there
- uninstalling removes only schedules whose program is in the installation folder; backups, log and settings stay
- dist/wimlib holds only wimlib-imagex.exe, libwim-15.dll and the licence texts
- rejected: Inno Setup (not on this PC); NSIS 3.11 is in %LOCALAPPDATA%\tauri\NSIS
- tags: installer, cloud, nsis

### D-029 · 2026-12-28 · Program settings are a sheet over the window
- decision: like the settings of Prism that the user sent: parts at the side, cards with rows; opened by the gear below the side column, next to a button for light and dark. No search box and no guide card, there are only three parts
- the settings of a backup stay a page of their own
- the installer counts restic and rclone in the needed space (AddSize in setup/AWBack.nsi, KB; change it with their versions)
- tags: gui

### D-030 · 2026-12-28 · One cloud storage of each kind, chosen per backup
- each kind has its own file cloud-s3.dat, cloud-sftp.dat, cloud-google.dat; cloud.dat of 0.1.0 is renamed on first use
- a backup names its storages (--cloud=s3 --cloud=google); --cloud alone, as in tasks saved by 0.1.0, means all connected ones
- one storage that fails does not stop the others, but the run counts as not sent
- connecting the same kind again is editing: empty secrets keep the old ones, nothing is saved unless the storage opens. Google signs in again on every edit, which also renews an ended sign-in
- rejected: any number of storages with free names (more fields and choices than anybody asked for)
- tags: cloud, gui

### D-031 · 2026-12-29 · The box in the side column shows the free space of all drives
- decision: one short line per drive (letter, bar, free space), the destination of the chosen backup with the mark of the program and also while it is away; amber under 10% free; total and label on hover; more than six drives scroll
- it is read every 3 s on every page and during a job; a new drive starts a full refresh only when no job runs, the end of the job does it otherwise
- left out: drives without a size (empty card reader, closed BitLocker) and discs
- rejected by the user's choice: taking the box away, or one line for the backup disk only
- pictures without a build: headless Chrome with a made-up window.__TAURI__ (N-012), inside a function, or its names collide with those of app.js
- tags: gui

### D-032 · 2026-12-29 · The program makes the VSS snapshot itself, tells SQL Server only, and opens files ahead on eight threads
- decision: src/vss.rs makes one snapshot of all source drives; wimlib reads from its path. All files are opened beside it, 8 at a time, unless they are on a hard disk with a head. If the snapshot fails, a warning is printed and wimlib makes its own as before
- why: the user wanted more speed and SQL Server told. wimlib tells no writer and opens one file after the other, while Defender holds each new program for seconds (N-019 to N-022)
- only the writer of SQL Server is enabled: with all of them, Windows deletes files such as Outlook's *.ost from the snapshot (registry key FilesNotToSnapshot), and they would silently be missing from the backup
- vssapi.dll is loaded only for a backup, because the same program has to start in WinPE
- rejected: another tool than wimlib (restic: a folder with a password instead of one file, restore from WinPE would have to be made anew); an exclusion in Defender (less safe, and not needed)
- tags: vss, sql, defender, performance

### D-033 · 2026-12-29 · Recovery disk: first page with Restore and Back up; the user goes to the file or folder himself
- decision: no search for backups any more in the window; drive, folder, *.wim file, version. A backup: drive, drive and folder to save to, confirm. Both lists are the same pages
- why: the user tried the USB disk on a real computer: it could only restore, and the search took long and was of no use
- the backup goes into the same file as in Windows: name of the computer and letter of the drive are read from the registry file of the Windows on the disks (names_in_windows; WinPE is MINWINPC and letters differ) and given to 'AWBack backup' as COMPUTERNAME and the hidden --letter. Without a Windows the name is PC
- the window passes --keep 4294967295: removing old versions stays with the runs in Windows
- no snapshot in WinPE (it has vssapi.dll but no service, and nothing uses the files); cancel ends a job object, because WinPE has no taskkill
- 'AWBack restore' in text still searches
- left out: backups of folders, a new folder, network shares, choosing another file name
- tags: rescue, winpe, gui

### D-034 · 2026-12-29 · Recovery USB and ISO from the recovery environment (WinRE) of the running Windows; the ADK only if there is none
- decision: Winre.wim where `reagentc /info` says, or System32\Recovery while it is switched off; boot files from C:\Windows\Boot. Else the installed ADK add-on; else an error with a button (`AWBack add-on`) that downloads and opens Microsoft's installer
- why: the ADK is a large download that nobody has; WinRE is in nearly every Windows, is as new as Windows itself, has BitLocker, and holds the network and disk drivers of this computer. An ISO takes 28 s instead of minutes
- winpeshl.ini is deleted from the copy, so that startnet.cmd runs instead of the menu of WinRE. The original on the hidden partition is only read
- price: boot.wim is about 1 GB on this computer (sound drivers of 200 MB in it); 2 GB of memory are enough
- rejected: silent installation of the ADK (its licence is the user's to accept); shipping a WinPE of our own (not allowed)
- open: only the boot manager signed with the certificate of 2011 is used. A computer that has revoked it needs bootmgfw_EX.efi of C:\Windows\Boot\EFI_EX and efisys_noprompt_EX.bin of DVD_EX
- tags: winpe, winre, usb, iso

### D-035 · 2026-12-29 · Files are opened ahead in the order in which wimlib reads them, on up to 16 threads
- decision: src/vss.rs opens files up to 700 bytes while it walks the folders, notes the place on the disk of all others (disk::place_of, a handle without rights, FSCTL_GET_RETRIEVAL_POINTERS) and opens them sorted by it. 8 to 16 threads, as many as there are cores
- why: wimlib sorts by the first cluster; files in NTFS's own table have none and come first (seen in the offsets of a WIM, and in cmp_windows_files of its source). Opened folder by folder, wimlib kept coming to files that Defender had not seen: 5 ms for a small one, 10 ms for a larger one, 0.1 ms the second time. That is the 200 files a second of N-031
- measured on quarters of a node_modules, files not opened before, folders as source: before, wimlib had written nothing after 14 and after 44 s and went on only when everything was opened (18 and 47 s); now it follows directly behind (7 MB after 4 s, 34 MB after 10 s). 16 threads opened 25 to 45 % more files a second than 8
- the whole drive C, afterwards (I-014): it does NOT help there, because Defender forgets a file after some minutes, and 16 threads keep 14 cores busy. To be decided again: leave it out when the programs are excluded in Defender, and for a whole drive without the exclusion keep only about a minute ahead or go back to 8 threads. Fragmented files come first when the source is folders, here they are opened by their place
- the total work of Defender stays the same, about 1000 files a second; what is gained is that E is written meanwhile
- replaces the order and the 8 threads of D-032
- tags: performance, defender, vss, wimlib

### D-036 · 2026-12-29 · Switch for the exclusions in Windows Defender, in Program settings, General, Speed; off at first
- decision (the user, 2026-12-29): the window sets and removes the exclusion of AWBack.exe and wimlib-imagex.exe of its own folder (backup::set_defender_exclusion, PowerShell, both in one command) and asks before it is turned on; the uninstaller removes it
- why: without it a backup of the whole drive C takes hours (I-014, N-037)
- its state is read from HKLM\SOFTWARE\Microsoft\Windows Defender\Exclusions\Processes, which only an administrator can read, not kept by AWBack; an exclusion set by hand shows as on
- rejected: setting it silently or at installation, since files in a backup are then not scanned while they are saved or restored; a command in the CLI (nobody asked)
- tried 2026-12-29 with a copy in a temporary folder as administrator: on and off in 0.9 s each, the list afterwards as before; the page in the browser with made-up answers. Not tried: the switch in the real window, the uninstaller
- tags: defender, performance, gui

### D-037 · 2026-12-30 · In the window the check of the file after every backup is off at first
- decision (the user, 2026-12-30): `verify` is false in DRIVE_PLAN of gui/ui/app.js; backups that are already set up keep their setting. The finished message says "checked" only when it was. The command line still checks unless --no-verify
- why: the check takes most of the time of a run (N-025; 75 to 80 minutes for the whole drive C on E)
- consequence: without the check, old backups are removed after a run that was not checked; the file is still checked before a restore
- answers the open question of a weekly check (N-025): not built
- tags: verify, performance, gui
