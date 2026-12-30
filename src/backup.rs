use crate::{BackupArgs, Compression, Event, When, cloud, confirm_erase, disk, drive_of, quietly, restore, tool, vss, wim};
use anyhow::{Context, Error, Result, bail};
use clap::ValueEnum;
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf, absolute};
use std::ptr::{null, null_mut};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows_registry::LOCAL_MACHINE;
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSendMessageW,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_SHARE_READ};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, GetCurrentProcess, SetPriorityClass};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_RIGHT, MB_RTLREADING, SW_SHOWNORMAL};

/// Start of the description of a backup of folders, which cannot be restored as a drive.
pub const FOLDERS: &str = "Folders of ";

/// What wimlib leaves out of a drive when it is not given a list.
const NEVER_NEEDED: &str = r"
\$ntfs.log
\hiberfil.sys
\pagefile.sys
\swapfile.sys
\System Volume Information
\RECYCLER
\$RECYCLE.BIN
\Windows\CSC
";

/// Start of the error when only what comes after the backup failed.
const GOOD: &str = "the backup is good, but";
const AFTER_FAILED: &str = "the backup is good, but the command after it failed";
const NOT_SENT: &str = "the backup is good, but it was not sent to the cloud";

pub fn backup(args: &BackupArgs) -> Result<()> {
    if args.if_due && !(connected(&args.to) && is_due(&runs(&args.id()), &now())) {
        println!("Nothing to do: the backup disk is not connected, or today's backup is done.");
        return Ok(());
    }
    if args.low_priority {
        // wimlib and the commands inherit it.
        unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
    }
    let result = create_with_retries(args);
    let line = match &result {
        Ok(summary) => format!("OK, {summary}"),
        Err(e) => format!("FAILED: {e:#}").replace(['\r', '\n'], " "),
    };
    let now = now();
    let told_today = runs(&args.id()).last().is_some_and(|(time, outcome)| time[..10] == now[..10] && failed(outcome));
    // Scheduled runs have no window to read. The log is on this computer because the backup disk may be
    // what is missing, and also next to the image for the day this computer is gone.
    let log = |folder: &Path| -> Result<()> {
        let mut log = std::fs::File::options().create(true).append(true).open(folder.join(LOG))?;
        Ok(writeln!(log, "{now} {}: {line}", args.id())?)
    };
    let _ = log(&args.to);
    let here = log_folder();
    let logged = std::fs::create_dir_all(&here).map_err(Error::from).and_then(|_| log(&here));
    if args.notify
        && !told_today
        && let Err(e) = &result
    {
        tell(args, e);
    }
    if args.shutdown {
        if idle() < Duration::from_secs(600) {
            println!("The computer stays on because somebody is using it.");
        } else if let Err(e) = tool("shutdown", &["/s", "/t", "60"]) {
            println!("WARNING: the computer was not turned off: {e:#}");
        }
    }
    result?;
    logged.context("the backup is good, but the log was not written")
}

/// False if there was a good backup today.
fn is_due(runs: &[(String, String)], now: &str) -> bool {
    !runs.iter().any(|(time, outcome)| time[..10] == now[..10] && (!failed(outcome) || outcome.contains(GOOD)))
}

/// Time since the last key or mouse movement. Turning off closes programs without saving, and a missed
/// run may be made up just when somebody starts to work.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let known = unsafe { GetLastInputInfo(&mut last) } != 0;
    Duration::from_millis(if known { unsafe { GetTickCount() }.wrapping_sub(last.dwTime).into() } else { 0 })
}

fn create_with_retries(args: &BackupArgs) -> Result<String> {
    for left in (1..=args.retry).rev() {
        match create_with_commands(args) {
            Err(e) if !format!("{e:#}").starts_with(GOOD) => {
                println!("WARNING: {e:#}\nTrying again in {} min; tries left: {left}", args.retry_wait);
                std::thread::sleep(Duration::from_secs(60 * u64::from(args.retry_wait)));
            }
            result => return result,
        }
    }
    create_with_commands(args)
}

fn create_with_commands(args: &BackupArgs) -> Result<String> {
    check(args)?;
    std::fs::create_dir_all(&args.to)?;
    let run = |command: &Option<String>| command.as_deref().map_or(Ok(()), shell);
    let result = run(&args.before).context("the command before the backup failed").and_then(|_| create(args));
    // It may have to start again what the first command stopped, so it always runs.
    let after = run(&args.after).context(AFTER_FAILED);
    if let (Err(_), Err(e)) = (&result, &after) {
        println!("WARNING: the command after the backup failed too: {}", e.root_cause());
    }
    let summary = result?;
    after?;
    let Some(clouds) = &args.cloud else {
        return Ok(summary);
    };
    let sent = image_path(&args.to, &args.id()).and_then(|image| cloud::send(&image, clouds)).context(NOT_SENT)?;
    Ok(format!("{summary}, sent {sent}"))
}

fn shell(command: &str) -> Result<()> {
    println!("Running: {command}");
    // cmd removes the outer quotes and keeps the rest as it is. Without input, nothing can wait for a key.
    let status = Command::new("cmd").args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\"")).stdin(Stdio::null()).status()?;
    if !status.success() {
        // Without the command, which could hold a password: this text goes into the logs.
        bail!("{status}");
    }
    Ok(())
}

const LOG: &str = "AWBack.log";
const LANGUAGE: &str = "language.txt";

pub(crate) fn log_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default()).join("AWBack")
}

/// The language of messages and of new recovery disks: Persian unless the window program was set to English.
/// In a file, because scheduled runs do not see the settings of the window.
pub fn english() -> bool {
    std::fs::read_to_string(log_folder().join(LANGUAGE)).is_ok_and(|language| language == "en")
}

pub fn set_english(on: bool) -> Result<()> {
    std::fs::create_dir_all(log_folder())?;
    Ok(std::fs::write(log_folder().join(LANGUAGE), if on { "en" } else { "fa" })?)
}

fn failed(outcome: &str) -> bool {
    outcome.starts_with("FAILED")
}

/// False if the drive or share is not connected.
pub fn connected(to: &Path) -> bool {
    to.ancestors().last().is_some_and(Path::exists)
}

/// Shows a failure on the desktop. It does not wait for an answer: a task that is still running
/// would keep the next backup from starting.
fn tell(args: &BackupArgs, error: &Error) {
    let (id, english) = (args.id(), english());
    let reason = match (connected(&args.to), english) {
        (true, _) => format!("{error:#}"),
        (false, true) => "The backup disk is not connected.".into(),
        (false, false) => "دیسک پشتیبان وصل نیست.".into(),
    };
    let headline = match (&reason, english) {
        (r, true) if r.starts_with(NOT_SENT) => format!("The backup “{id}” was made, but it was not sent to every cloud."),
        (r, false) if r.starts_with(NOT_SENT) => format!("پشتیبان «{id}» گرفته شد، ولی به ابر فرستاده نشد."),
        (r, true) if r.starts_with(GOOD) => format!("The backup “{id}” was made, but the command after it failed."),
        (r, false) if r.starts_with(GOOD) => format!("پشتیبان «{id}» گرفته شد، ولی دستور پس از آن ناموفق بود."),
        (_, true) => format!("The backup “{id}” was not made."),
        (_, false) => format!("پشتیبان «{id}» گرفته نشد."),
    };
    let text = format!("{headline}\n\n{reason}");
    if tell_in_window(&text) {
        return;
    }
    let (title, text) = (disk::wide("AWBack"), disk::wide(&text));
    let bytes = |s: &[u16]| (s.len() * 2) as u32;
    let mut answer = 0;
    let shown = unsafe {
        WTSSendMessageW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            title.as_ptr(),
            bytes(&title),
            text.as_ptr(),
            bytes(&text),
            MB_ICONERROR | if english { 0 } else { MB_RIGHT | MB_RTLREADING },
            0,
            &mut answer,
            0,
        )
    };
    if shown == 0 {
        println!("WARNING: the message was not shown: {}", std::io::Error::last_os_error());
    }
}

/// Lets the window program show the message in its own look; false if it could not be started.
/// ShellExecuteW, because a child of Command would inherit the output of this program and keep it open.
fn tell_in_window(text: &str) -> bool {
    let Ok(exe) = std::env::current_exe().map(|exe| exe.with_file_name("AWBack-gui.exe")) else { return false };
    let (file, arguments) = (disk::wide(&exe.to_string_lossy()), disk::wide(&format!("--message {}", quoted(text))));
    let started = unsafe {
        ShellExecuteW(null_mut(), null(), file.as_ptr(), arguments.as_ptr(), null(), SW_SHOWNORMAL)
    };
    started as usize > 32
}

/// End time and outcome of the runs of one backup, oldest first.
pub fn runs(id: &str) -> Vec<(String, String)> {
    let log = std::fs::read_to_string(log_folder().join(LOG)).unwrap_or_default();
    let run = |line: &str| {
        let outcome = line.get(20..)?.strip_prefix(id)?.strip_prefix(": ")?;
        Some((line[..19].to_string(), outcome.to_string()))
    };
    log.lines().filter_map(run).collect()
}

/// The image file that holds the backups of a drive or of folders of this computer.
pub fn image_path(to: &Path, id: &str) -> Result<PathBuf> {
    Ok(to.join(image_name(&std::env::var("COMPUTERNAME")?, id)))
}

pub fn image_name(computer: &str, id: &str) -> String {
    format!("{computer}-{id}.wim")
}

/// A file for a program that reads its input from one; removed afterwards.
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str, content: impl AsRef<[u8]>) -> Result<TempFile> {
        let file = TempFile(std::env::temp_dir().join(format!("AWBack-{}-{name}", std::process::id())));
        std::fs::write(&file.0, content)?;
        Ok(file)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Returns the numbers for the log.
fn create(args: &BackupArgs) -> Result<String> {
    let started = Instant::now();
    let computer = std::env::var("COMPUTERNAME")?;
    let image = image_path(&args.to, &args.id())?;
    let size = || std::fs::metadata(&image).map_or(0, |m| m.len());
    let size_before = size();
    let name = now();
    let sources = if args.folder.is_empty() {
        vec![PathBuf::from(format!(r"{}:\", args.source))]
    } else {
        args.folder.iter().map(|folder| Ok(full_path(folder)?.into())).collect::<Result<_>>()?
    };
    // WinPE cannot make one, and nothing there uses the files.
    let in_use = !restore::in_winpe();
    let snapshot = in_use.then(|| vss::Snapshot::new(&sources)).and_then(|snapshot| {
        snapshot.inspect_err(|e| println!("WARNING: {e:#}. wimlib makes the snapshot; databases are saved as after a power cut.")).ok()
    });
    let read_from = match &snapshot {
        Some(snapshot) => sources.iter().map(|path| snapshot.path(path)).collect::<Result<Vec<_>>>()?,
        None => sources.clone(),
    };
    let list = TempFile::new("folders.txt", source_list(&sources, &read_from))?;
    let listed = exclusions(args)? + &online_only(&sources, &read_from);
    let exclusions = TempFile::new("exclusions.txt", &listed)?;

    // Returns the files that could not be read and are not in the backup.
    let capture = |command: &str, file: &Path, options: &[&str]| -> Result<Vec<String>> {
        let mut line: Vec<OsString> = vec![command.into()];
        if args.folder.is_empty() {
            line.extend([read_from[0].clone().into(), file.into(), name.clone().into()]);
            line.push(format!("{}: of {computer}", args.own_letter()).into());
        } else {
            line.extend([list.0.clone().into(), file.into(), name.clone().into()]);
            line.extend([format!("{FOLDERS}{computer}").into(), "--source-list".into()]);
        }
        // --norpfix keeps link targets as they are. Otherwise links to C: would point to whatever letter
        // the drive has in WinPE while restoring.
        line.extend(["--norpfix"].iter().chain(options).map(OsString::from));
        line.push(format!("--config={}", exclusions.0.display()).into());
        if in_use && snapshot.is_none() {
            line.push("--snapshot".into());
        }
        let run = || {
            if snapshot.is_none() {
                return wim::run(&line);
            }
            let on_hard_disk = |path: &Path| {
                let place = drive_of(path).ok().flatten().and_then(|letter| disk::find_volume(letter).ok()?.place);
                place.is_some_and(|place| disk::has_a_head(place.0))
            };
            let ahead = sources.iter().zip(&read_from).filter(|(path, _)| !on_hard_disk(path)).map(|(_, from)| from.clone());
            vss::with_files_opened_ahead(ahead.collect(), || wim::run(&line))
        };
        let mut left_out = vec![];
        if let Err(e) = run() {
            // Without the snapshot, files that are in use would count too.
            if !wim::could_not_read(&e) || (in_use && snapshot.is_none()) {
                return Err(e);
            }
            println!("WARNING: {e:#}\nReading all files to find those that cannot be read. Then the backup starts again without them.");
            let list;
            (list, left_out) = unreadable(&sources, &read_from, &listed);
            if left_out.is_empty() {
                return Err(e);
            }
            std::fs::write(&exclusions.0, listed + &list)?;
            run()?;
        }
        drop(snapshot);
        if !args.no_verify {
            wim::verify(file)?;
        }
        Ok(left_out)
    };
    let left_out = if image.exists() {
        // Data that is already in the file is stored only once. --update-of would be faster, but it
        // trusts timestamps, which Windows does not update for files held open (databases).
        capture("append", &image, &[])?
    } else {
        let partial = image.with_extension("wim.partial");
        // Level 20 of LZX comes close to the size of the default level in much less time.
        let compress = match args.compression {
            Compression::None => "--compress=none",
            Compression::Fast => "--compress=XPRESS",
            Compression::Normal => "--compress=LZX:20",
            Compression::High => "--compress=LZX:100",
        };
        let left_out = capture("capture", &partial, &[compress])?;
        std::fs::rename(&partial, &image)?;
        left_out
    };
    let size_full = size();

    // Old backups go only after the new one is known to be good.
    let images = wim::images(&image)?;
    let names: Vec<&str> = images.iter().map(|i| i.name.as_str()).collect();
    let old = expired(&names, args);
    for &index in old.iter().rev() {
        wim::delete(&image, index)?;
    }
    let free_space = || {
        let result = wim::compact(&image);
        if let Err(e) = &result {
            println!("WARNING: the backup is good, but the space of removed backups was not freed: {e:#}");
        }
        result.is_ok()
    };
    if args.compact && !old.is_empty() {
        free_space();
    }
    if let Some(limit) = args.max_size.map(|mb| u64::from(mb) << 20) {
        let oldest = 1 + u32::from(args.keep_first);
        let mut left = (names.len() - old.len()) as u32;
        // Freeing comes first: where it fails, removing backups would not make the file smaller.
        while size() > limit && free_space() && size() > limit {
            if left <= oldest {
                println!("WARNING: the file is still larger than the limit; the backups in it always stay");
                break;
            }
            wim::delete(&image, oldest)?;
            left -= 1;
        }
    }
    println!("Backup {name} is in {}", image.display());
    let left_out = match left_out.as_slice() {
        [] => String::new(),
        files => format!(", left out {}: {}", files.len(), files[..files.len().min(5)].join("; ")),
    };
    Ok(format!(
        "{} s, data {}, added {}, freed {}{left_out}",
        started.elapsed().as_secs(),
        images.last().map_or(0, |i| i.bytes),
        size_full.saturating_sub(size_before),
        size_full.saturating_sub(size())
    ))
}

/// Numbers of the backups to remove. The newest one always stays, however old the others are.
fn expired(names: &[&str], args: &BackupArgs) -> Vec<u32> {
    let Some((newest, older)) = names.split_last() else { return vec![] };
    let is_old = |i: usize| match args.keep_days {
        None => names.len() - i > args.keep as usize,
        Some(days) => match (day_number(newest), day_number(older[i])) {
            (Some(today), Some(day)) => today - day > days.into(),
            _ => false,
        },
    };
    (usize::from(args.keep_first)..older.len()).filter(|&i| is_old(i)).map(|i| i as u32 + 1).collect()
}

/// Number of the day in a backup name such as "2026-12-27 20:00:01", to count the days between two.
fn day_number(name: &str) -> Option<i64> {
    let mut parts = name.get(..10)?.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    // With March as the first month, the leap day is the last day of the year.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    Some(365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day)
}

/// Absolute path without a backslash at the end.
fn full_path(path: &Path) -> Result<String> {
    Ok(absolute(path)?.display().to_string().trim_end_matches('\\').to_string())
}

/// Folders for wimlib's --source-list and where to read them from; D:\a\b becomes \D\a\b in the backup.
fn source_list(folders: &[PathBuf], read_from: &[PathBuf]) -> String {
    let line = |(folder, from): (&PathBuf, &PathBuf)| {
        format!("\"{}\" \"\\{}\"\n", from.display(), folder.display().to_string().replacen(':', "", 1))
    };
    folders.iter().zip(read_from).map(line).collect()
}

/// wimlib's list of what to leave out. Its paths start at the folder being read and count for every
/// folder of the backup, so with several folders a path could also hit a wrong one and is refused.
fn exclusions(args: &BackupArgs) -> Result<String> {
    let root = match args.folder.as_slice() {
        [] => Some(format!("{}:", args.source)),
        [folder] => Some(full_path(folder)?),
        _ => None,
    };
    let mut list = String::from("[ExclusionList]\n");
    if args.folder.is_empty() {
        list += NEVER_NEEDED;
    }
    for given in &args.exclude {
        let pattern = given.trim().replace('/', "\\");
        let mut pattern = pattern.trim_end_matches('\\');
        if pattern.contains('\\') {
            let Some(root) = &root else {
                bail!("cannot leave out {given}: a backup of several folders takes only names such as *.tmp");
            };
            if pattern.get(..root.len()).is_some_and(|start| start.eq_ignore_ascii_case(root)) {
                pattern = &pattern[root.len()..];
            }
            if !pattern.starts_with('\\') || pattern.starts_with(r"\\") {
                bail!("cannot leave out {given}: it is not in {root}");
            }
        }
        if pattern.contains([':', '"', '\n', '\r']) {
            bail!("cannot leave out {given}: it is not a file name or path");
        }
        if pattern.trim_matches(['*', '?', '.', '\\']).is_empty() {
            bail!("cannot leave out {given:?}: nothing would be left");
        }
        list += &format!("\"{pattern}\"\n");
    }
    Ok(list)
}

/// Lines for wimlib's list with the files that are only online, such as those of OneDrive or of a phone. Windows
/// does not fetch them for a snapshot, and a single one would end the whole backup.
fn online_only(sources: &[PathBuf], read_from: &[PathBuf]) -> String {
    let (mut list, mut count) = (String::new(), 0);
    // Without the key no program of this kind is there.
    for root in cloud_folders().unwrap_or_default() {
        for (source, from) in sources.iter().zip(read_from) {
            let (folder, inside) = match (rest_of(&root, source), rest_of(source, &root)) {
                (Some(rest), _) if rest.as_os_str().is_empty() => (from.clone(), String::new()),
                (Some(rest), _) => (from.join(rest), format!(r"\{}", rest.display())),
                (_, Some(_)) => (from.clone(), String::new()),
                _ => continue,
            };
            let mut found = vec![];
            // A folder that is not there any more stays in the registry.
            let Ok((files, _)) = find_online_only(&folder, &inside, &mut found) else { continue };
            count += files;
            found.retain(|path| only_in(from, read_from, path));
            list.extend(found.iter().map(|path| format!("\"{path}\"\n")));
        }
    }
    if count > 0 {
        println!("WARNING: {count} files are only online (in a cloud or on a phone) and are not in the backup.");
    }
    list
}

/// Paths on wimlib's list count for every folder of the backup. Better a failure than a file missing from another one.
fn only_in(from: &Path, read_from: &[PathBuf], path: &str) -> bool {
    !read_from.iter().any(|other| other != from && other.join(&path[1..]).exists())
}

/// Lines for wimlib's list with the files that cannot be read and are not `listed` yet, and the paths of these files.
fn unreadable(sources: &[PathBuf], read_from: &[PathBuf], listed: &str) -> (String, Vec<String>) {
    let (mut list, mut files) = (String::new(), vec![]);
    for (source, from) in sources.iter().zip(read_from) {
        for file in vss::unreadable(from) {
            let Ok(rest) = file.strip_prefix(from) else { continue };
            let path = format!(r"\{}", rest.display());
            let known = Path::new(&path).ancestors().any(|part| listed.lines().any(|line| Path::new(line.trim_matches('"')) == part));
            if !known && only_in(from, read_from, &path) {
                list += &format!("\"{path}\"\n");
                files.push(source.join(rest).display().to_string());
                println!("WARNING: cannot be read and is not in the backup: {}", source.join(rest).display());
            }
        }
    }
    (list, files)
}

/// Adds the paths of what is only online to `found`; a folder with nothing else in it counts as one path.
/// Returns the number of such files and whether there is something else.
fn find_online_only(folder: &Path, inside: &str, found: &mut Vec<String>) -> std::io::Result<(usize, bool)> {
    let (mut files, mut others, before) = (0, false, found.len());
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let data = entry.metadata()?;
        let path = format!(r"{inside}\{}", entry.file_name().display());
        if data.is_dir() && let Ok((more, other)) = find_online_only(&entry.path(), &path, found) {
            files += more;
            others |= other;
        } else if data.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0 {
            files += 1;
            found.push(path);
        } else {
            others = true;
        }
    }
    if files > 0 && !others && !inside.is_empty() {
        found.truncate(before);
        found.push(inside.into());
    }
    Ok((files, others))
}

/// The folders that programs such as OneDrive and Phone Link have registered, of all users.
fn cloud_folders() -> windows_registry::Result<Vec<PathBuf>> {
    let list = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager")?;
    let mut folders = vec![];
    for name in list.keys()? {
        if let Ok(users) = list.open(format!(r"{name}\UserSyncRoots")) {
            folders.extend(users.values()?.filter_map(|(_, path)| String::try_from(path).ok()).map(PathBuf::from));
        }
    }
    Ok(folders)
}

/// What comes after `folder` in `path`, in upper or lower case.
fn rest_of<'a>(path: &'a Path, folder: &Path) -> Option<&'a Path> {
    let mut parts = path.components();
    folder.components().all(|part| parts.next().is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(part))).then(|| parts.as_path())
}

/// Refuses what cannot work, before anything is written.
fn check(args: &BackupArgs) -> Result<()> {
    exclusions(args)?;
    let to = full_path(&args.to)?;
    let mut sources = vec![args.source];
    if !args.folder.is_empty() {
        sources.clear();
        for folder in &args.folder {
            let path = full_path(folder)?;
            let letter = drive_of(folder)?.with_context(|| format!("{path} is not on a drive of this computer"))?;
            if path.len() == 2 {
                bail!("{path} is a whole drive; use --source for it");
            }
            if !folder.is_dir() {
                bail!("the folder {path} was not found");
            }
            if Path::new(&to.to_lowercase()).starts_with(path.to_lowercase()) {
                bail!("the backup cannot be stored in a folder being backed up");
            }
            sources.push(letter);
        }
    }
    let target = drive_of(&args.to)?;
    if args.folder.is_empty() && target == Some(args.source) {
        bail!("the backup cannot be stored on the drive being backed up");
    }
    let target = target.map(disk::find_volume).transpose()?;
    if let Some(target) = &target
        && target.fs == "FAT32"
    {
        bail!("{}: is FAT32, which cannot hold files over 4 GB; use NTFS or exFAT", target.letter);
    }
    sources.sort();
    sources.dedup();
    for letter in sources {
        let source = disk::find_volume(letter)?;
        if source.fs != "NTFS" {
            bail!("{letter}: is not an NTFS drive");
        }
        if let Some(target) = &target
            && let (Some(a), Some(b)) = (source.place, target.place)
            && a.0 == b.0
        {
            let to = target.letter;
            println!("WARNING: {to}: is on the same physical disk as {letter}:; if that disk fails, the backup is lost too.");
        }
    }
    Ok(())
}

fn task_name(id: &str) -> String {
    format!("AWBack {id}")
}

/// The task is made from XML because the plain `schtasks` options cannot ask for a missed run to be
/// made up later, stop on battery power and limit the command line to 261 characters.
pub fn schedule(args: &BackupArgs, when: &When) -> Result<()> {
    if when.is_never() {
        bail!("give a start time with --time, or an event with --on");
    }
    check(args)?;
    create_schedule(args, when)
}

fn create_schedule(args: &BackupArgs, when: &When) -> Result<()> {
    let task = task_name(&args.id());
    create_task(&task, &task_xml(args, when)?)?;
    println!("Task \"{task}\" was created; it runs while you are signed in.");
    Ok(())
}

impl When {
    fn is_never(&self) -> bool {
        self.time.is_empty() && self.on.is_empty()
    }
}

/// The name or drive letter in the name of an image file of this computer.
fn id_of(image: &Path) -> Result<String> {
    let start = format!("{}-", std::env::var("COMPUTERNAME")?);
    let name = image.file_name().unwrap_or_default().to_string_lossy();
    let id = name.strip_prefix(&start).and_then(|rest| rest.strip_suffix(".wim"));
    id.map(String::from).with_context(|| format!("{} is not an image file of this computer", image.display()))
}

/// Moves or renames the image file. The old file and the old task stay until the new ones are complete.
pub fn move_image(from: &Path, args: &BackupArgs, when: &When) -> Result<()> {
    let old = id_of(from)?;
    let new = args.id();
    check(args)?;
    let exists = from.exists();
    if !exists && !connected(from) {
        bail!("the disk of {} is not connected", from.display());
    }
    let to = image_path(&args.to, &new)?;
    // A name that differs only in upper and lower case is the same file.
    if exists && to.exists() && full_path(&to)?.to_lowercase() != full_path(from)?.to_lowercase() {
        bail!("{} already exists; choose another name or folder", to.display());
    }
    std::fs::create_dir_all(&args.to)?;
    let copied = match std::fs::rename(from, &to) {
        Ok(()) => false,
        // Before the first backup there is only the schedule to change.
        Err(_) if !exists => false,
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {
            let partial = to.with_extension("wim.partial");
            let result = copy("Copying file data", from, &partial, 0).and_then(|_| wim::verify(&partial)).and_then(|_| Ok(std::fs::rename(&partial, &to)?));
            if result.is_err() {
                let _ = std::fs::remove_file(&partial);
            }
            result?;
            true
        }
        Err(e) => return Err(e).with_context(|| format!("cannot move {}", from.display())),
    };
    if !when.is_never()
        && let Err(e) = create_schedule(args, when)
    {
        let undone = if !exists {
            Ok(())
        } else if copied {
            std::fs::remove_file(&to)
        } else {
            std::fs::rename(&to, from)
        };
        if undone.is_err() {
            println!("WARNING: the image file is now {}", to.display());
        }
        return Err(e);
    }
    // The backup is complete in its new place, so nothing below makes the move a failure.
    let warn = |what: &str, result: Result<()>| {
        if let Err(e) = result {
            println!("WARNING: {what}: {e:#}");
        }
    };
    if copied {
        warn("the old image file is still there", std::fs::remove_file(from).map_err(Error::from));
    }
    if task_name(&old).to_lowercase() != task_name(&new).to_lowercase() && is_scheduled(&old) {
        warn("the old schedule is still there", unschedule(&old));
    }
    if old != new {
        warn("the log still has the old name", rename_in_log(&old, &new));
    }
    println!("The image file is {} {}", if exists { "now" } else { "going to be" }, to.display());
    Ok(())
}

fn rename_in_log(old: &str, new: &str) -> Result<()> {
    let path = log_folder().join(LOG);
    let Ok(log) = std::fs::read_to_string(&path) else { return Ok(()) };
    let renamed: String = log.lines().map(|line| renamed(line, old, new) + "\n").collect();
    Ok(std::fs::write(path, renamed)?)
}

/// A line of the log is "2026-12-27 20:00:01 name: outcome".
fn renamed(line: &str, old: &str, new: &str) -> String {
    match line.get(20..).and_then(|rest| rest.strip_prefix(old)).filter(|rest| rest.starts_with(": ")) {
        Some(rest) => format!("{}{new}{rest}", &line[..20]),
        None => line.into(),
    }
}

/// A progress line like those of wimlib.
pub(crate) fn show_progress(what: &str, done: u64, total: u64) {
    let (unit, name) = if total < 1 << 30 { (1 << 20, "MiB") } else { (1 << 30, "GiB") };
    let amount = |bytes: u64| bytes as f64 / f64::from(unit);
    print!("\r{what}: {:.1} {name} of {:.1} {name} ({}%) done", amount(done), amount(total), done * 100 / total.max(1));
    let _ = std::io::stdout().flush();
}

/// Copies a file and shows the progress. `flags` are those of Windows for the new file.
pub(crate) fn copy(what: &str, from: &Path, to: &Path, flags: u32) -> Result<()> {
    // Nothing may write to the file meanwhile, or that would be lost.
    let mut source = std::fs::File::options().read(true).share_mode(FILE_SHARE_READ).open(from)?;
    let total = source.metadata()?.len();
    let mut target = std::fs::File::options().write(true).create(true).truncate(true).custom_flags(flags).open(to)?;
    let (mut buffer, mut done, mut shown) = (vec![0; 4 << 20], 0, Instant::now());
    loop {
        let n = source.read(&mut buffer)?;
        target.write_all(&buffer[..n]).with_context(|| format!("cannot write {}", to.display()))?;
        done += n as u64;
        if n == 0 || shown.elapsed() > Duration::from_millis(500) {
            shown = Instant::now();
            show_progress(what, done, total);
        }
        if n == 0 {
            println!();
            return Ok(target.sync_all()?);
        }
    }
}

/// Deletes the file first: while a backup runs that fails, and then nothing has changed.
pub fn discard(image: &Path) -> Result<()> {
    let id = id_of(image)?;
    println!("{} and all backups in it will be deleted for good.", image.display());
    confirm_erase("DELETE")?;
    std::fs::remove_file(image)?;
    if is_scheduled(&id) { unschedule(&id) } else { Ok(()) }
}

fn create_task(name: &str, xml: &str) -> Result<()> {
    let file = TempFile::new("task.xml", xml.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>())?;
    schtasks(&["/Create", "/F", "/TN", name, "/XML", &file.0.to_string_lossy()]).context("the task was not created")
}

/// Without a console window, because the window of the program calls it too.
fn schtasks(args: &[&str]) -> Result<()> {
    quietly(Command::new("schtasks").args(args).creation_flags(CREATE_NO_WINDOW))
}

/// The task that opens the window when the user signs in. Windows does not start programs that need an
/// administrator from its own list of startup apps. No backup has an empty id.
const WINDOW_TASK: &str = "AWBack";

/// Called by the window for itself.
pub fn set_open_at_logon(on: bool) -> Result<()> {
    if on { create_task(WINDOW_TASK, &xml(LOGON, false, "--hidden")?) } else { schtasks(&["/Delete", "/F", "/TN", WINDOW_TASK]) }
}

pub fn opens_at_logon() -> bool {
    schtasks(&["/Query", "/TN", WINDOW_TASK]).is_ok()
}

/// The programs that open the files of a backup. Defender has to leave out both, or it is no faster.
fn readers() -> Result<[String; 2]> {
    let programs = [std::env::current_exe()?.with_file_name("AWBack.exe"), wim::dir()?.join("wimlib-imagex.exe")];
    Ok(programs.map(|program| program.display().to_string()))
}

/// Called by the window for itself. Defender does not look at the files that these two programs open any more, or does again.
pub fn set_defender_exclusion(on: bool) -> Result<()> {
    let programs = readers()?.map(|program| format!("'{}'", program.replace('\'', "''"))).join(",");
    let verb = if on { "Add" } else { "Remove" };
    // Both in one command: Defender missed the second of two that came shortly after each other.
    let command = format!("{verb}-MpPreference -ExclusionProcess {programs} -ErrorAction Stop");
    quietly(Command::new("powershell").args(["-NoProfile", "-Command", &command]).creation_flags(CREATE_NO_WINDOW))?;
    if defender_excluded() != on {
        bail!("Windows Defender did not change its exclusions");
    }
    Ok(())
}

/// Only an administrator can see it.
pub fn defender_excluded() -> bool {
    let list = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows Defender\Exclusions\Processes");
    let (Ok(list), Ok(programs)) = (list, readers()) else { return false };
    programs.iter().all(|program| list.get_type(program).is_ok())
}

/// An argument in quotes, the way Windows programs read it: backslashes are special only before a quote.
fn quoted(arg: &str) -> String {
    let (mut line, mut backslashes) = (String::from("\""), 0);
    for c in arg.chars() {
        if c == '"' {
            line += &"\\".repeat(backslashes + 1);
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        line.push(c);
    }
    line + &"\\".repeat(backslashes) + "\""
}

/// The command line that repeats this backup. Tasks run below normal priority without being told.
fn command_line(args: &BackupArgs) -> Result<String> {
    let mut line = format!("backup --notify \"--to={}\"", full_path(&args.to)?);
    if args.folder.is_empty() {
        line += &format!(" --source={}", args.source);
    }
    if let Some(name) = &args.name {
        line += &format!(" \"--name={name}\"");
    }
    for folder in &args.folder {
        line += &format!(" \"--folder={}\"", full_path(folder)?);
    }
    for pattern in &args.exclude {
        line += &format!(" {}", quoted(&format!("--exclude={pattern}")));
    }
    match args.keep_days {
        Some(days) => line += &format!(" --keep-days={days}"),
        None => line += &format!(" --keep={}", args.keep),
    }
    if args.keep_first {
        line += " --keep-first";
    }
    if args.compact {
        line += " --compact";
    }
    if let Some(mb) = args.max_size {
        line += &format!(" --max-size={mb}");
    }
    if args.compression != Compression::Normal {
        line += &format!(" --compression={}", args.compression.to_possible_value().unwrap().get_name());
    }
    if args.retry > 0 {
        line += &format!(" --retry={} --retry-wait={}", args.retry, args.retry_wait);
    }
    if args.shutdown {
        line += " --shutdown";
    }
    match args.cloud.as_deref() {
        Some([]) => line += " --cloud",
        Some(clouds) => clouds.iter().for_each(|kind| line += &format!(" --cloud={kind}")),
        None => {}
    }
    if args.no_verify {
        line += " --no-verify";
    }
    for (option, command) in [("before", &args.before), ("after", &args.after)] {
        if let Some(command) = command {
            line += &format!(" {}", quoted(&format!("--{option}={command}")));
        }
    }
    Ok(line)
}

/// Windows logs this event for every connected disk, and with capacity 0 for a removed one. The delay
/// gives the drive time to appear.
const DISK_CONNECTED: &str = "<EventTrigger><Subscription>\
    &lt;QueryList&gt;&lt;Query&gt;&lt;Select Path=\"Microsoft-Windows-Partition/Diagnostic\"&gt;\
    *[System[EventID=1006]][EventData[Data[@Name='Capacity']!='0']]\
    &lt;/Select&gt;&lt;/Query&gt;&lt;/QueryList&gt;</Subscription><Delay>PT30S</Delay></EventTrigger>";

const LOGON: &str = "<LogonTrigger><Delay>PT1M</Delay></LogonTrigger>";

fn task_xml(args: &BackupArgs, when: &When) -> Result<String> {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: &str = "<January /><February /><March /><April /><May /><June /><July /><August /><September />\
                          <October /><November /><December />";
    let days = if let Some(date) = when.date {
        format!(
            "<ScheduleByMonth><DaysOfMonth><Day>{date}</Day></DaysOfMonth><Months>{MONTHS}</Months></ScheduleByMonth>"
        )
    } else if when.day.is_empty() {
        "<ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>".to_string()
    } else {
        let days: String = when.day.iter().map(|&day| format!("<{} />", DAYS[day as usize])).collect();
        format!("<ScheduleByWeek><DaysOfWeek>{days}</DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>")
    };
    let repeat = when.every.map_or(String::new(), |hours| {
        format!("<Repetition><Interval>PT{hours}H</Interval><Duration>P1D</Duration></Repetition>")
    });
    let today = &now()[..10];
    let trigger = |time: &String| {
        format!(
            "<CalendarTrigger>{repeat}<StartBoundary>{today}T{time}:00</StartBoundary>{days}</CalendarTrigger>"
        )
    };
    let on = |event: &Event| match event {
        Event::Connect => DISK_CONNECTED,
        Event::Logon => LOGON,
        Event::Lock => "<SessionStateChangeTrigger><StateChange>SessionLock</StateChange></SessionStateChangeTrigger>",
    };
    let if_due = if when.on.is_empty() { "" } else { " --if-due" };
    let triggers: String = when.time.iter().map(trigger).chain(when.on.iter().map(|e| on(e).to_string())).collect();
    xml(&triggers, when.wake, &(command_line(args)? + if_due))
}

/// A task that runs this program.
fn xml(triggers: &str, wake: bool, arguments: &str) -> Result<String> {
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
    Ok(format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?>
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">
  <Triggers>{triggers}</Triggers>
  <Principals><Principal id=\"Author\">
    <LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel>
  </Principal></Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <WakeToRun>{wake}</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context=\"Author\"><Exec>
    <Command>{exe}</Command>
    <Arguments>{arguments}</Arguments>
  </Exec></Actions>
</Task>",
        exe = escape(&std::env::current_exe()?.display().to_string()),
        arguments = escape(arguments),
    ))
}

pub fn unschedule(id: &str) -> Result<()> {
    schtasks(&["/Delete", "/F", "/TN", &task_name(id)])
}

pub fn is_scheduled(id: &str) -> bool {
    schtasks(&["/Query", "/TN", &task_name(id)]).is_ok()
}

fn now() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Day;

    fn args() -> BackupArgs {
        BackupArgs {
            to: r"E:\A & B\".into(),
            source: 'C',
            letter: None,
            folder: vec![],
            name: None,
            exclude: vec![],
            keep: 3,
            keep_days: None,
            keep_first: false,
            compact: false,
            cloud: None,
            max_size: None,
            compression: Compression::Normal,
            low_priority: false,
            retry: 0,
            retry_wait: 5,
            shutdown: false,
            no_verify: false,
            notify: false,
            before: None,
            after: None,
            if_due: false,
        }
    }

    #[test]
    fn events_run_once_a_day() {
        let run = |time: &str, outcome: &str| (time.to_string(), outcome.to_string());
        let today = "2026-12-28 15:00:00";
        let failed_after = format!("FAILED: {GOOD}: x");
        assert!(is_due(&[], today));
        assert!(is_due(&[run("2026-12-27 23:59:59", "OK, 1 s"), run("2026-12-28 09:00:00", "FAILED: x")], today));
        assert!(!is_due(&[run("2026-12-28 09:00:00", "OK, 1 s"), run("2026-12-28 10:00:00", "FAILED: x")], today));
        assert!(!is_due(&[run("2026-12-28 09:00:00", &failed_after)], today));
        let when = When { time: vec![], on: vec![Event::Connect], every: None, day: vec![], date: None, wake: false };
        assert!(task_xml(&args(), &when).unwrap().contains("--keep=3 --if-due<"));
        let two = BackupArgs { cloud: Some(vec!["s3".into(), "google".into()]), ..args() };
        assert!(task_xml(&two, &when).unwrap().contains(" --cloud=s3 --cloud=google"));
    }

    #[test]
    fn quotes_survive_the_command_line() {
        assert_eq!(quoted(r#"a "b\" c\"#), r#""a \"b\\\" c\\""#);
    }

    #[test]
    fn task_repeats_the_backup() {
        let mut args = args();
        let weekly = When { time: vec!["20:15".into()], on: vec![], every: None, day: vec![Day::Fri, Day::Sat], date: None, wake: true };
        let xml = task_xml(&args, &weekly).unwrap();
        assert!(xml.contains(r#"backup --notify "--to=E:\A &amp; B" --source=C --keep=3<"#));
        assert!(xml.contains("T20:15:00</StartBoundary>") && xml.contains("<Friday /><Saturday />"));
        args.name = Some("My disk".into());
        args.compression = Compression::High;
        args.retry = 2;
        args.shutdown = true;
        assert_eq!(
            command_line(&args).unwrap(),
            r#"backup --notify "--to=E:\A & B" --source=C "--name=My disk" --keep=3 --compression=high --retry=2 --retry-wait=5 --shutdown"#
        );
        args = self::args();
        args.name = Some("My files".into());
        args.folder = vec![r"D:\a b\".into()];
        args.exclude = vec!["*.tmp".into(), r"D:\a b\c\".into()];
        args.keep_days = Some(7);
        args.keep_first = true;
        args.max_size = Some(2048);
        assert_eq!(
            command_line(&args).unwrap(),
            r#"backup --notify "--to=E:\A & B" "--name=My files" "--folder=D:\a b" "--exclude=*.tmp" "--exclude=D:\a b\c\\" --keep-days=7 --keep-first --max-size=2048"#
        );
    }

    #[test]
    fn exclusions_hit_only_what_was_named() {
        let list = |folders: &[&str], pattern: &str| {
            let args = BackupArgs {
                folder: folders.iter().map(PathBuf::from).collect(),
                exclude: vec![pattern.into()],
                ..args()
            };
            exclusions(&args).map(|list| list.lines().last().unwrap().to_string()).ok()
        };
        assert_eq!(list(&[], r"c:\Users\*\Temp\*").unwrap(), r#""\Users\*\Temp\*""#);
        assert_eq!(list(&[], r"\Temp\").unwrap(), r#""\Temp""#);
        assert_eq!(list(&[r"D:\a\"], r"D:\A\b").unwrap(), r#""\b""#);
        assert_eq!(list(&[r"D:\a", r"D:\b"], "node_modules").unwrap(), r#""node_modules""#);
        for (folders, pattern) in [
            (&[][..], r"D:\Temp"), (&[], "*"), (&[], r"C:\*"), (&[], "C:"), (&[], ""), (&[], r"a\b"),
            (&[r"D:\a"], r"D:\ab\c"), (&[r"D:\a"], r"D:\a"), (&[r"D:\a", r"D:\b"], r"D:\a\c"),
        ] {
            assert_eq!(list(folders, pattern), None, "{pattern}");
        }
    }

    #[test]
    fn a_folder_with_only_online_files_is_one_path() {
        let folder = std::env::temp_dir().join(format!("AWBack-online-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(r"a\b")).unwrap();
        std::fs::write(folder.join(r"a\b\local"), "x").unwrap();
        // Windows does not let a test set the attribute, so only what is left alone can be seen here.
        assert_eq!(find_online_only(&folder, "", &mut vec![]).unwrap(), (0, true));
        std::fs::remove_dir_all(folder).unwrap();
        let rest = |path, folder| rest_of(Path::new(path), Path::new(folder)).map(|rest| rest.display().to_string());
        assert_eq!(rest(r"C:\Users\a\OneDrive", r"c:\").unwrap(), r"Users\a\OneDrive");
        assert_eq!(rest(r"C:\Users\a", r"C:\users\A").unwrap(), "");
        assert_eq!(rest(r"C:\Users\ab", r"C:\Users\a"), None);
        assert_eq!(rest(r"C:\Users", r"C:\Users\a"), None);
    }

    #[test]
    fn a_new_name_changes_only_the_lines_of_that_backup() {
        let line = "2026-12-27 20:00:01 C: OK, 1 s";
        assert_eq!(renamed(line, "C", "My disk"), "2026-12-27 20:00:01 My disk: OK, 1 s");
        assert_eq!(renamed("2026-12-27 20:00:01 C 2: OK, 1 s", "C", "x y"), "2026-12-27 20:00:01 C 2: OK, 1 s");
        assert_eq!(renamed("short", "C", "x y"), "short");
        let pc = std::env::var("COMPUTERNAME").unwrap();
        assert_eq!(id_of(Path::new(&format!(r"E:\b\{pc}-a.b c.wim"))).unwrap(), "a.b c");
        assert!(id_of(Path::new(r"E:\b\other.wim")).is_err());
    }

    #[test]
    fn folders_keep_their_drive_in_the_backup() {
        let list = source_list(&[r"D:\a b".into(), r"C:\c".into()], &[r"\\?\X\a b".into(), r"C:\c".into()]);
        assert_eq!(list, "\"\\\\?\\X\\a b\" \"\\D\\a b\"\n\"C:\\c\" \"\\C\\c\"\n");
    }

    #[test]
    fn old_backups_go_by_number_or_by_age() {
        let names = ["2026-02-20 10:00:00", "2026-02-27 10:00:00", "other", "2026-03-06 09:00:00"];
        let expired = |names: &[&str], keep, keep_days, keep_first| {
            expired(names, &BackupArgs { keep, keep_days, keep_first, ..args() })
        };
        assert_eq!(expired(&names, 3, None, false), [1]);
        assert_eq!(expired(&names, 9, None, false), [0u32; 0]);
        assert_eq!(expired(&names, 1, Some(7), false), [1]); // 7 days old is not older than 7 days
        assert_eq!(expired(&names, 1, Some(6), false), [1, 2]);
        assert_eq!(expired(&names[..1], 1, Some(1), false), [0u32; 0]);
        assert_eq!(expired(&names, 1, None, true), [2, 3]);
        assert_eq!(expired(&names[..1], 1, None, true), [0u32; 0]);
        assert_eq!(day_number("2028-03-01").unwrap() - day_number("2028-02-28").unwrap(), 2);
        assert_eq!(day_number("2027-01-01").unwrap() - day_number("2026-12-31").unwrap(), 1);
    }
}
