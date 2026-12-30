[فارسی](README.md) | **English**

# AWBack

Full backup of a Windows drive, or of some folders, into one WIM file while Windows is running, and quick recovery from a WinPE USB disk.
`wimlib` does the main work; this program takes care of the snapshot, the versions to keep, the safe choice of the destination, and booting.

![Home page](docs/images/home-en.png)

## Features

- Backs up a whole drive or several folders without interrupting your work.
- All versions in one file; repeated data is stored only once, and the file can be checked after every backup or at any time.
- Schedules by day, week, month or every few hours, or when a disk is connected, you sign in, or the computer is locked.
- Browse and search the files of any version, and restore a file or a folder.
- A rescue USB disk or ISO file that brings the whole Windows back, to one drive or a new disk, and makes a backup when Windows does not start; with
  BitLocker support.
- An encrypted second copy in a cloud: S3 storage, your own server over SFTP, or Google Drive; one or several side by side, chosen for each backup.
- A window in Persian and English, dark and light, and a command line for everything.

**Download:** the installer `AWBack-setup.exe` on the [releases page](https://github.com/akmfad1/AWBack/releases/latest). “Program settings → About” checks for a new version.

The `dist` folder has everything: `AWBack-gui.exe` (the window), `AWBack.exe` (the command line) and the `wimlib` folder. The three
must stay together. The installer `AWBack-setup.exe` puts them into `Program Files` and has an option for the tools of the [cloud copy](#cloud-copy).
Uninstalling also removes the schedules of that installation and its exclusion in Windows Defender; backup files, the log and the settings stay.

## The window

Open `AWBack-gui.exe` (it needs administrator rights). The accent colour is the state of the backup: green means recent, amber more than
7 days old (you can change this in the program settings), red means that there is no backup, its disk is not connected or the last run
failed, and blue that a job is running. The list at the side shows the state of all backups at once.

**The language** is Persian at first. To change it, open «تنظیمات برنامه» (the gear below the side column) and choose English at the top.
Messages in Windows and the menu next to the clock follow it.

### Side list

Choose a backup, make a new one (a whole drive or several folders), and see the free space of the backup disk. The arrow next to a backup
(or a right click) opens its menu: check, search, open file location, rename, copy the settings, delete several versions, move to another
place, and delete. Deleting keeps the backup file unless you tick the box for it.

### Home

Source and destination with their sizes and free space, a warning about an unsuitable destination (same disk, too little space), backing up,
checking, a chart of what each run added, and the versions, each with its files and a delete button. During a job, the progress and a chart
of the speed:

![A backup is running](docs/images/job-en.png)

### Files

Browse and search a version, and restore files or folders to another place. Existing files are never overwritten.

![Files of a version](docs/images/files-en.png)

### Report

Every run with the size it added, its time and the space it freed, or the reason why it failed.

### Backup settings

Folders, destination, schedule, how long to keep versions, and what to leave out. A schedule is daily, on days of the week or monthly; once,
twice or every few hours. If the computer is off at that time, the backup runs after it is turned on. An event can take the place of the time:
a disk is connected, you sign in to Windows, or the computer is locked. Commands before and after, tries after a failure, turning the computer
off, compression and priority are here too. For a new backup, the “What to leave out” list already has temporary files and browser caches;
change it with + and −.

![Settings of a backup](docs/images/settings-en.png)

### Rescue USB

Makes the recovery disk, or the same system as an ISO file.

![Making a rescue USB disk](docs/images/usb-en.png)

### Program settings

The gear below the side column opens them; the button beside it changes between light and dark. They hold the language, the [cloud copy](#cloud-copy), opening next to the clock when you sign in, staying there when the window is closed, the exclusion in Windows Defender, dark or light, text size, and when to warn.
Scheduled backups are run by the Task Scheduler of Windows and do not need the program to be open; you only have to be signed in (a locked
screen is fine).

The whole Windows cannot be restored in the window, only from the USB disk (or with the `restore` command), because a running Windows cannot
be replaced.

All commands below except `list`, `verify`, `extract`, `delete`, `compact`, `cloud` and `disks` need an administrator window.

## Everyday use

```powershell
.\AWBack.exe backup --to E:\Backup
.\AWBack.exe schedule --to E:\Backup --time 20:00 --day FRI
.\AWBack.exe list E:\Backup\PC-C.wim
.\AWBack.exe verify E:\Backup\PC-C.wim
.\AWBack.exe extract E:\Backup\PC-C.wim --index 2 --to D:\Restored \Users\me\Documents
.\AWBack.exe delete E:\Backup\PC-C.wim --index 1
.\AWBack.exe compact E:\Backup\PC-C.wim
.\AWBack.exe unschedule
```

A backup of several folders, with a name of your choice:

```powershell
.\AWBack.exe backup --to E:\Backup --name MySource --folder D:\Work --folder D:\Photos --exclude node_modules --exclude *.tmp --keep-days 7 --compact
.\AWBack.exe schedule --to E:\Backup --name MySource --folder D:\Work --time 09:00 --time 15:01 --day SAT --day WED --wake
.\AWBack.exe unschedule --name MySource
```

- `--name` works for a drive too (`--source C --name MyDisk`). With different names, one drive can have several separate backups; without a
  name, the file is named after the drive letter.
- `--exclude` leaves out a name (such as `*.tmp`) or a path (such as `C:\Users\*\Downloads`). With several folders, only names are accepted.
- Files that are only online (OneDrive, or a phone connected with Phone Link) have no content on the disk and are not in the backup; the output says how many.
- A file that cannot be read (a bad place on the disk, for example) does not end the backup. All files are read once to find such files, and the
  backup starts again without them, which takes longer. The output and the log name them.
- `--keep-days` keeps the versions of the last few days instead of a number of versions. The latest version is never deleted.
- `--keep-first` never deletes the first version.
- `--max-size 51200` limits the file, in megabytes: the oldest versions are deleted and the file is written again until it is below the limit.
  The latest version always stays.
- `--compact` frees the space of deleted versions at once; good for a small backup, slow for hundreds of gigabytes.
- `--every 4` runs every four hours, and `--date 1` on the first day of every month.
- `--on connect` runs when a disk is connected instead of at a time (`logon` is signing in to Windows, `lock` is locking the computer). One backup
  is made a day; if the backup disk is not connected, nothing happens and no message appears.
- `--before "command"` runs before the backup, and if it fails, no backup is made. `--after "command"` always runs, even after a failure. For
  SQL Server the easiest way is a `.cmd` file (`--before D:\Scripts\dump.cmd`) with this line:
  `sqlcmd -S . -E -b -Q "BACKUP DATABASE MyDb TO DISK='D:\Dump\MyDb.bak' WITH INIT"`
- `--retry 3 --retry-wait 5` tries three more times after a failure, five minutes apart.
- `--shutdown` turns the computer off afterwards, unless somebody used it in the last ten minutes.
- `--low-priority` leaves the processor to other programs; scheduled runs always do.
- `--compression none|fast|normal|high` counts only when the backup file is made.
- A backup of folders comes back with `extract`, not with `restore`.

`move` changes the name or the place of a backup file together with its schedule and history. Its options are those of `backup` and `schedule`, with
the new name and place. To another disk, the file is first copied and checked, and then the old one is deleted. `discard` deletes a backup file with all its
versions and its schedule **for good**, and asks for the word `DELETE` first:

```powershell
.\AWBack.exe move --from E:\Backup\PC-C.wim --to F:\Backup --source C --name MyDisk --time 20:00 --day FRI
.\AWBack.exe discard F:\Backup\PC-MyDisk.wim
```

- All versions are in one file, and repeated data is stored once. By default the last three versions are kept (`--keep`).
- In the window, the check of the whole file after every backup is off at first; the settings of each backup turn it on. On the command line it is on,
  and `--no-verify` skips it. With the check, an old version is deleted only after it succeeds. The file is also checked before a restore.
- Deleting an old version does not free its space at once; `compact` does, and needs as much free space as the file itself meanwhile.
- Every run reads all files, so that changes in open files (such as databases) are not missed. Windows Defender scans every file as it is read, which
  takes most of the time; this is why the files of an SSD are opened ahead.
- “Program settings → General → Speed” tells Defender not to scan the files that AWBack and wimlib open, which makes the backup of a whole drive much
  faster. It is off at first. Defender still scans a file when another program opens it, but not while AWBack backs it up or restores it.
- The result of every run is written to `C:\ProgramData\AWBack\AWBack.log` and next to the backup file, so it is recorded even if the backup
  disk is not connected.
- If a scheduled backup fails, the program shows a message; for failures in a row, once a day.
- The destination must be NTFS, exFAT or a network folder, and is best on another physical disk.

## Cloud copy

The second copy of the backup file is for the day the computer and the backup disk are lost together. Connect a storage once in “Program settings”,
one of each kind, so up to three side by side. Then choose one or more of them at “After each backup, also send a copy to” in the settings of each backup.
“Send to the cloud” on the home page sends at once to the same ones, or to all if none is chosen.

![Cloud copy in the program settings](docs/images/cloud-en.png)

“Edit…” changes the address and keys of a connected storage. Passwords left empty stay as they were.

The tools for this are optional and do not come with the program: `restic` (about 14 MB) and, for Google Drive, `rclone` (about 32 MB more). Choose them in the
installer, or press “Download the cloud tools” on that page later. They come from the official GitHub pages of their makers and are checked.

- **S3 storage** (Amazon and others like it): address, bucket, access key and secret key. Make the bucket beforehand and keep it private.
- **Your own server (SFTP):** the server must accept this computer by an SSH key, without a password.
- **Google Drive:** in the [Google Cloud Console](https://console.cloud.google.com) make a project, turn on the Google Drive API, make an OAuth client of the type
  Desktop app and publish the app (while it is in testing, the sign-in ends after seven days). Type its client ID and client secret in the
  program and sign in in the browser. AWBack sees only its own files in the drive.

```powershell
.\AWBack.exe cloud tools --google
.\AWBack.exe cloud connect s3 --endpoint https://s3.example.com --bucket backup --key-id KEY
.\AWBack.exe cloud connect sftp --host example.com --user backup
.\AWBack.exe cloud connect google --client-id ID
.\AWBack.exe backup --to F:\Backup --cloud=s3 --cloud=google
.\AWBack.exe cloud send F:\Backup\PC-C.wim
.\AWBack.exe cloud list
.\AWBack.exe cloud get 1a2b3c4d --to D:\Restore
.\AWBack.exe cloud delete 1a2b3c4d
```

- **Write the password for the copies down somewhere outside this computer.** The data is encrypted with it before it is sent; without it nobody can open the copies.
- Only new parts are sent each time, but the whole file is read from the disk. Freeing the space of old versions (`compact`) changes a large part of the file,
  which is then sent again; do that once in a while, not after every backup.
- Sending a large file for the first time can take days. After an interruption the next run continues from about the same place.
- On the command line, `--cloud` alone means all connected storages. `cloud connect` for the same kind again changes it; an empty answer keeps the password.
- The last two copies of each file stay in each storage. If one storage cannot be reached, the others still get their copy. If sending fails, the backup itself is still there and the program shows a message.
- To restore, first download the whole file (on another computer: open the program and connect the same storage with the same password), then use it like any
  other backup file. The rescue USB disk does not connect to the cloud.
- Keys and passwords are kept in `C:\ProgramData\AWBack` (files `cloud-*.dat`), encrypted by Windows so that only this Windows user can open them.

## Recovery USB disk (once)

The recovery disk is made from the recovery environment of your own Windows (WinRE), so normally nothing else has to be installed. A USB disk of
2 GB is enough. Find its number with `disks`. **The USB disk is erased completely.**

```powershell
.\AWBack.exe disks
.\AWBack.exe usb --disk 1
```

Instead of a USB disk you can make an ISO file, for a virtual machine or a USB disk made with Ventoy or Rufus. This erases nothing, but replaces an ISO
file of the same name:

```powershell
.\AWBack.exe iso D:\AWBack.iso
```

The ISO starts only in UEFI mode. The USB disk and the ISO also work with Secure Boot switched on, and the computer needs at least 2 GB of memory.

If the recovery environment of Windows is switched off or missing, the program says so. Then the free but large “Windows PE add-on for the Windows
ADK” from Microsoft is needed. The button “Get it from Microsoft” or this command downloads and opens its installer:

```powershell
.\AWBack.exe add-on
```

The window of the USB disk and the ISO is in the language that was chosen in the program settings when they were made; to change it, make them again.
USB disks made with an old version of the program have only the text mode and should be made again as well.

Then start the computer from it once, to be sure that it starts and sees the backup disk.

## Recovery

Connect the backup disk and the USB disk, and start the computer from the USB disk (UEFI). A window opens by itself, which works with the ↑ and ↓ keys and
Enter, or with the mouse; Esc goes one step back. Choose “Restore” or “Back up” on the first page.

![Recovery window](docs/images/rescue-en.png)

1. **Backup**: open the drive and the folder of the backup file, choose the file (ending with `wim`) and then the version; the latest is at the top.
   If the drive is locked with BitLocker, choose it and enter its 48-digit recovery key or its password.
2. **Destination**: the part that will be erased is red on the bar of the disk.
   - **Only one drive**: the other partitions of the same disk (such as D) stay.
   - **The whole disk**: the disk is erased and partitioned again; for a new disk.
3. **Confirm**: tick “I know that … will be erased” and press “Erase and restore”.
4. **Restore**: the backup is checked first, and you can cancel until the check ends; after that the destination is erased.

A restore in text: choose “Command line” and run `AWBack restore`. If the window does not open, this text version comes up by itself.

Drive letters in WinPE may differ from those in Windows; look at the name and size, not only at the letter.

### A backup from the USB disk

Choose the drive, then the drive and folder to save to, and press “Start the backup”. The name of the computer and the letter of the drive are read from
its own Windows; if the folder already has the backup file of that drive (such as `PC-C.wim`), the new version is added to it and the earlier ones stay.
Backups of folders can be made only in Windows.

## Limits

- Only UEFI computers with a GPT disk.
- A backup disk with BitLocker needs a USB disk made with this version or a newer one. Keep the recovery key somewhere other than this computer.
  In Windows, a backup on connecting the disk is made only if auto-unlock is on for that disk.
- A BitLocker drive is not encrypted after a restore; turn BitLocker on again.
- Restoring to a whole disk does not make the Recovery partition of Windows.
- SQL Server is told before the files are read and holds its databases ready for a moment. If that fails, a warning is printed and they are saved
  as after a sudden power cut; use `--before` to take an own backup of an important database as well. Other databases (such as MySQL) are not told.

## Building and testing

```powershell
cargo build --release --workspace
Copy-Item target\release\AWBack.exe, target\release\AWBack-gui.exe dist
node test\lang.mjs
powershell -ExecutionPolicy Bypass -File test\e2e.ps1 -Work C:\Temp\wbtest
powershell -ExecutionPolicy Bypass -File test\e2e-folders.ps1 -Work C:\Temp\wbtest2
```

`lang.mjs` finds texts of the window without a translation. `e2e-folders.ps1` tests folders, exclusions, retention, commands, schedules, events, renaming, moving,
deleting and the cloud copy. `e2e.ps1` runs in a normal administrator window (not inside the Claude app, where `reg load` does not work) and works only on its own
virtual disks. The result is in `log.txt` of the same folder. With `-Bootable` the disks are kept for a virtual machine.
The test of the cloud copy needs `dist/cloud`, which `AWBack.exe cloud tools --google` makes; the versions and hashes of the two programs are in `src/cloud.rs`.
The installer is made with NSIS: `makensis setup\AWBack.nsi`, after the programs were copied to `dist`.
AWBack is under the [MIT licence](LICENSE). `wimlib-imagex` is licensed under GPL version 3; the text is in `dist/wimlib`, and its source is at [wimlib.net](https://wimlib.net).
