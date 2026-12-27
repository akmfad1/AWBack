//! Window for wimback. It reads disks and backups through the wimback library and runs `wimback.exe`,
//! which must be in the same folder, for everything that takes long or changes something.

#![windows_subsystem = "windows"]

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use wimback::{backup, browse, disk, wim};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Errors reach the page as text.
type Answer<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[derive(Default)]
struct App {
    /// Process id of the running job.
    job: Mutex<Option<u32>>,
    /// The image file open on the files page. Reading its file tree takes seconds, so it stays open.
    open: Mutex<Option<(PathBuf, browse::Browser)>>,
}

#[derive(Serialize)]
struct Volume {
    letter: char,
    label: String,
    fs: String,
    size: u64,
    free: u64,
    disk: Option<u32>,
}

#[derive(Serialize)]
struct Disk {
    number: u32,
    model: String,
    size: u64,
    usb: bool,
}

#[derive(Serialize)]
struct Drives {
    volumes: Vec<Volume>,
    disks: Vec<Disk>,
    system: char,
}

#[tauri::command(async)]
fn drives() -> Answer<Drives> {
    let volumes = disk::volumes().into_iter().map(|v| Volume {
        letter: v.letter,
        label: v.label,
        fs: v.fs,
        size: v.size,
        free: v.free,
        disk: v.place.map(|p| p.0),
    });
    let disks = disk::disks().into_iter().map(|d| Disk {
        number: d.number,
        usb: d.is_usb_or_vhd(),
        model: d.model,
        size: d.size,
    });
    Ok(Drives { volumes: volumes.collect(), disks: disks.collect(), system: wimback::system_letter().map_err(text)? })
}

#[derive(Serialize)]
struct Backup {
    index: u32,
    name: String,
    bytes: u64,
}

#[derive(Serialize)]
struct Backups {
    image: PathBuf,
    /// False if the drive or share is not connected.
    connected: bool,
    size: u64,
    backups: Vec<Backup>,
    /// The last line of the log, if the last run failed.
    failure: Option<String>,
}

#[tauri::command(async)]
fn backups(to: PathBuf, source: char) -> Answer<Backups> {
    let image = backup::image_path(&to, source).map_err(text)?;
    let connected = to.ancestors().last().is_some_and(Path::exists);
    let size = fs::metadata(&image).map_or(0, |m| m.len());
    let images = if size > 0 { wim::images(&image).map_err(text)? } else { vec![] };
    let log = fs::read_to_string(to.join("wimback.log")).unwrap_or_default();
    let last = log.lines().rfind(|line| line.contains(&format!(" {source}: ")));
    Ok(Backups {
        image,
        connected,
        size,
        backups: images.into_iter().map(|i| Backup { index: i.index, name: i.name, bytes: i.bytes }).collect(),
        failure: last.filter(|line| line.contains(": FAILED: ")).map(String::from),
    })
}

#[derive(Serialize)]
struct File {
    path: String,
    dir: bool,
    size: u64,
    modified: i64,
}

/// Files in a folder of a backup, or files found by name if `search` is not empty.
#[tauri::command(async)]
fn files(app: State<App>, image: PathBuf, index: u32, folder: &str, search: &str) -> Answer<Vec<File>> {
    let mut open = app.open.lock().unwrap();
    if open.as_ref().is_none_or(|(path, _)| *path != image) {
        *open = None;
        *open = Some((image.clone(), browse::Browser::open(&image).map_err(text)?));
    }
    let (_, browser) = open.as_ref().unwrap();
    let found = if search.is_empty() { browser.list(index, folder) } else { browser.search(index, search, 500) };
    let found = found.map_err(text)?.into_iter();
    Ok(found.map(|e| File { path: e.path, dir: e.dir, size: e.size, modified: e.modified }).collect())
}

#[derive(Serialize)]
struct Schedule {
    time: String,
    /// English day name; none if daily.
    day: Option<String>,
}

#[tauri::command(async)]
fn schedule(source: char) -> Answer<Option<Schedule>> {
    let task = backup::scheduled(source).map_err(text)?;
    Ok(task.map(|(time, day)| Schedule { time, day }))
}

#[tauri::command]
fn show_folder(path: PathBuf) -> Answer<()> {
    Command::new("explorer").arg(path).spawn().map(drop).map_err(text)
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Job {
    Backup { to: PathBuf, source: char, keep: u32 },
    Verify { image: PathBuf },
    Compact { image: PathBuf },
    Delete { image: PathBuf, index: u32 },
    Extract { image: PathBuf, index: u32, to: PathBuf, paths: Vec<String> },
    Schedule { to: PathBuf, source: char, keep: u32, time: String, day: Option<String> },
    Unschedule { source: char },
    /// Model and size are what the user saw, to be sure that the number still means the same disk.
    Usb { disk: u32, model: String, size: u64 },
}

impl Job {
    /// Command line, and the text for questions the program asks.
    fn command(&self) -> Answer<(Vec<OsString>, String)> {
        fn args(items: &[&dyn AsRef<std::ffi::OsStr>]) -> Vec<OsString> {
            items.iter().map(|i| i.as_ref().to_owned()).collect()
        }
        let mut answer = String::new();
        let list = match self {
            Job::Backup { to, source, keep } => {
                args(&[&"backup", &"--to", to, &"--source", &source.to_string(), &"--keep", &keep.to_string()])
            }
            Job::Verify { image } => args(&[&"verify", image]),
            Job::Compact { image } => args(&[&"compact", image]),
            Job::Delete { image, index } => args(&[&"delete", image, &"--index", &index.to_string()]),
            Job::Extract { image, index, to, paths } => {
                let mut list = args(&[&"extract", image, &"--index", &index.to_string(), &"--to", to, &"--"]);
                list.extend(paths.iter().map(OsString::from));
                list
            }
            Job::Schedule { to, source, keep, time, day } => {
                let (source, keep) = (source.to_string(), keep.to_string());
                let mut list =
                    args(&[&"schedule", &"--to", to, &"--source", &source, &"--keep", &keep, &"--time", time]);
                if let Some(day) = day {
                    list.extend(args(&[&"--day", day]));
                }
                list
            }
            Job::Unschedule { source } => args(&[&"unschedule", &"--source", &source.to_string()]),
            Job::Usb { disk, model, size } => {
                let now = disk::find_disk(*disk).map_err(text)?;
                if now.model != *model || now.size != *size {
                    return Err("the disks have changed; choose the USB disk again".into());
                }
                answer = format!("ERASE DISK {disk}\n");
                args(&[&"usb", &"--disk", &disk.to_string()])
            }
        };
        Ok((list, answer))
    }
}

/// Starts a job. Its output lines arrive as `job` events and its result as one `job-end` event.
#[tauri::command(async)]
fn start(handle: AppHandle, app: State<App>, job: Job) -> Answer<()> {
    let mut running = app.job.lock().unwrap();
    if running.is_some() {
        return Err("another job is still running".into());
    }
    let (args, answer) = job.command()?;
    // An open image file could not be changed.
    *app.open.lock().unwrap() = None;

    let exe = std::env::current_exe().map_err(text)?.with_file_name("wimback.exe");
    let (output, writer) = std::io::pipe().map_err(text)?;
    let mut child = Command::new(&exe)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(writer.try_clone().map_err(text)?)
        .stderr(writer)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", exe.display()))?;
    let _ = child.stdin.take().unwrap().write_all(answer.as_bytes());
    *running = Some(child.id());

    std::thread::spawn(move || {
        let error = follow(&handle, output);
        let ok = child.wait().is_ok_and(|status| status.success());
        if let Job::Backup { to, source, .. } = &job
            && !ok
            && let Ok(image) = backup::image_path(to, *source)
        {
            // What is left of a first backup that did not finish.
            let _ = fs::remove_file(image.with_extension("wim.partial"));
        }
        *handle.state::<App>().job.lock().unwrap() = None;
        let _ = handle.emit("job-end", (ok, error));
    });
    Ok(())
}

/// Passes output lines to the page and returns the last ones, without progress lines, to explain a failure.
fn follow(handle: &AppHandle, mut output: impl Read) -> String {
    let (mut buffer, mut line, mut kept) = ([0; 4096], vec![], Vec::<String>::new());
    let mut sent = Instant::now() - Duration::from_secs(1);
    while let Ok(n @ 1..) = output.read(&mut buffer) {
        for &byte in &buffer[..n] {
            if byte != b'\r' && byte != b'\n' {
                line.push(byte);
                continue;
            }
            let text = String::from_utf8_lossy(&line).trim().to_string();
            line.clear();
            if text.is_empty() {
                continue;
            }
            let progress = text.ends_with("% done") || text.ends_with("% done)") || text.contains(" scanned (");
            if !progress {
                kept.push(text.clone());
            }
            if !progress || text.contains("(100%)") || sent.elapsed() > Duration::from_millis(100) {
                sent = Instant::now();
                let _ = handle.emit("job", &text);
            }
        }
    }
    kept.split_off(kept.len().saturating_sub(12)).join("\n")
}

#[tauri::command]
fn cancel(app: State<App>) {
    if let Some(id) = *app.job.lock().unwrap() {
        // With its children: wimlib does the work.
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &id.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            drives, backups, files, schedule, show_folder, start, cancel
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<App>().job.lock().unwrap().is_some()
            {
                api.prevent_close();
                let _ = window.emit("close-refused", ());
            }
        })
        .run(tauri::generate_context!())
        .expect("could not start the window");
}
