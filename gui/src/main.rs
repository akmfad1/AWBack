//! Window for AWBack. It reads disks and backups through the AWBack library and runs `AWBack.exe`,
//! which must be in the same folder, for everything that takes long or changes something.

#![windows_subsystem = "windows"]

use awback::{backup, browse, cloud, disk, wim};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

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
    /// Closing the window leaves the program next to the clock.
    stay: Mutex<bool>,
    /// What the message window says.
    messages: Mutex<Vec<String>>,
    /// Started only to show a message, so the program ends with it.
    only_message: Mutex<bool>,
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
    Ok(Drives { volumes: volumes.collect(), disks: disks.collect(), system: awback::system_letter().map_err(text)? })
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
    connected: bool,
    size: u64,
    backups: Vec<Backup>,
    /// End time and outcome of the latest runs, oldest first.
    runs: Vec<(String, String)>,
    scheduled: bool,
}

#[tauri::command(async)]
fn backups(to: PathBuf, id: &str) -> Answer<Backups> {
    let image = backup::image_path(&to, id).map_err(text)?;
    let size = fs::metadata(&image).map_or(0, |m| m.len());
    let images = if size > 0 { wim::images(&image).map_err(text)? } else { vec![] };
    let mut runs = backup::runs(id);
    Ok(Backups {
        image,
        connected: backup::connected(&to),
        size,
        backups: images.into_iter().map(|i| Backup { index: i.index, name: i.name, bytes: i.bytes }).collect(),
        runs: runs.split_off(runs.len().saturating_sub(100)),
        scheduled: backup::is_scheduled(id),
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
struct Cloud {
    kind: &'static str,
    place: String,
    options: HashMap<&'static str, String>,
}

/// The storages that are connected.
#[tauri::command(async)]
fn clouds() -> Vec<Cloud> {
    cloud::connected().into_iter().map(|c| Cloud { kind: c.kind, place: c.place, options: c.options.into_iter().collect() }).collect()
}

#[tauri::command]
fn cloud_tools(google: bool) -> bool {
    cloud::has_tools(google)
}

#[derive(Serialize)]
struct CloudCopy {
    id: String,
    name: String,
    time: String,
    bytes: u64,
}

#[tauri::command(async)]
fn cloud_copies(kind: String) -> Answer<Vec<CloudCopy>> {
    let copies = cloud::copies(&kind).map_err(text)?.into_iter();
    Ok(copies.map(|c| CloudCopy { id: c.id, name: c.name, time: c.time, bytes: c.bytes }).collect())
}

#[tauri::command]
fn show_folder(path: PathBuf) -> Answer<()> {
    let mut explorer = Command::new("explorer");
    if path.is_file() {
        explorer.raw_arg(format!("/select,\"{}\"", path.display()));
    } else {
        explorer.arg(path);
    }
    explorer.spawn().map(drop).map_err(text)
}

/// Opens the repository in the browser, or its newest version.
#[tauri::command]
fn open_repository(newest: bool) -> Answer<()> {
    let page = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
    let page = if newest { page } else { env!("CARGO_PKG_REPOSITORY") };
    Command::new("explorer").arg(page).spawn().map(drop).map_err(text)
}

/// Turns the computer off in a minute, or calls that off.
#[tauri::command]
fn shutdown(on: bool) -> Answer<()> {
    let args: &[&str] = if on { &["/s", "/t", "60"] } else { &["/a"] };
    Command::new("shutdown").args(args).creation_flags(CREATE_NO_WINDOW).spawn().map(drop).map_err(text)
}

#[tauri::command(async)]
fn opens_at_logon() -> bool {
    backup::opens_at_logon()
}

#[tauri::command(async)]
fn set_open_at_logon(on: bool) -> Answer<()> {
    backup::set_open_at_logon(on).map_err(text)
}

#[tauri::command(async)]
fn defender_excluded() -> bool {
    backup::defender_excluded()
}

#[tauri::command(async)]
fn set_defender_exclusion(on: bool) -> Answer<()> {
    backup::set_defender_exclusion(on).map_err(text)
}

#[tauri::command]
fn stay_after_close(app: State<App>, on: bool) {
    *app.stay.lock().unwrap() = on;
}

/// For what is not in the page: the menu next to the clock, messages of scheduled backups and new recovery disks.
#[tauri::command]
fn use_language(app: AppHandle, english: bool) -> Answer<()> {
    backup::set_english(english).map_err(text)?;
    set_tray_menu(&app, english).map_err(text)
}

#[tauri::command]
fn messages(app: State<App>) -> Vec<String> {
    app.messages.lock().unwrap().clone()
}

/// Called by the message window when it knows how high its text is.
#[tauri::command]
fn show_message(window: tauri::WebviewWindow, height: f64) -> Answer<()> {
    window.set_size(tauri::LogicalSize::new(MESSAGE_WIDTH, height)).map_err(text)?;
    window.center().map_err(text)?;
    window.show().map_err(text)
}

#[tauri::command]
fn close_message(window: tauri::WebviewWindow, open: bool) {
    if open {
        show(window.app_handle());
    }
    let _ = window.close();
}

/// One backup the user has set up.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    /// The name, or the letter of a drive without one.
    id: String,
    /// Drive letter; empty for a backup of folders.
    source: String,
    folders: Vec<PathBuf>,
    to: PathBuf,
    exclude: Vec<String>,
    keep: u32,
    /// `keep` counts days, not backups.
    keep_days: bool,
    #[serde(default)]
    keep_first: bool,
    compact: bool,
    #[serde(default)]
    cloud: Vec<String>,
    #[serde(default)]
    max_gb: Option<u32>,
    verify: bool,
    compression: String,
    low_priority: bool,
    /// Tries after a scheduled run failed, and the minutes between them.
    retry: u32,
    retry_wait: u32,
    /// Turns the computer off after a scheduled run.
    shutdown: bool,
    before: String,
    after: String,
    /// Empty without a schedule.
    repeat: String,
    /// Events that start a backup, instead of the times.
    on: Vec<String>,
    times: Vec<String>,
    every: Option<u32>,
    days: Vec<String>,
    date: Option<u32>,
    wake: bool,
}

impl Plan {
    fn id_arg(&self) -> String {
        format!("--{}={}", if self.id == self.source { "source" } else { "name" }, self.id)
    }

    fn args(&self, command: &str) -> Vec<OsString> {
        let path = |option: &str, path: &Path| {
            let mut arg = OsString::from(option);
            arg.push(path);
            arg
        };
        let mut list = vec![command.into(), self.id_arg().into(), path("--to=", &self.to)];
        if !self.source.is_empty() && self.source != self.id {
            list.push(format!("--source={}", self.source).into());
        }
        list.extend(self.folders.iter().map(|folder| path("--folder=", folder)));
        list.extend(self.exclude.iter().map(|pattern| format!("--exclude={pattern}").into()));
        list.push(format!("--{}={}", if self.keep_days { "keep-days" } else { "keep" }, self.keep).into());
        list.extend(self.keep_first.then(|| "--keep-first".into()));
        list.extend(self.compact.then(|| "--compact".into()));
        list.extend(self.cloud.iter().map(|kind| format!("--cloud={kind}").into()));
        list.extend(self.max_gb.map(|gb| format!("--max-size={}", gb * 1024).into()));
        list.push(format!("--compression={}", self.compression).into());
        list.extend(self.low_priority.then(|| "--low-priority".into()));
        list.extend((!self.verify).then(|| "--no-verify".into()));
        list.extend((!self.before.is_empty()).then(|| format!("--before={}", self.before).into()));
        list.extend((!self.after.is_empty()).then(|| format!("--after={}", self.after).into()));
        list
    }

    /// With the options that are only for runs without anybody at the window.
    fn schedule_args(&self, command: &str) -> Vec<OsString> {
        let mut list = self.args(command);
        if self.retry > 0 {
            list.extend([format!("--retry={}", self.retry).into(), format!("--retry-wait={}", self.retry_wait).into()]);
        }
        list.extend(self.shutdown.then(|| "--shutdown".into()));
        if self.repeat.is_empty() {
            return list;
        }
        if !self.on.is_empty() {
            list.extend(self.on.iter().map(|event| format!("--on={event}").into()));
            return list;
        }
        list.extend(self.times.iter().map(|time| format!("--time={time}").into()));
        list.extend(self.every.map(|hours| format!("--every={hours}").into()));
        list.extend(self.days.iter().map(|day| format!("--day={day}").into()));
        list.extend(self.date.map(|date| format!("--date={date}").into()));
        list.extend(self.wake.then(|| "--wake".into()));
        list
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Job {
    Backup { plan: Plan },
    Verify { image: PathBuf },
    Compact { image: PathBuf },
    Delete { image: PathBuf, indexes: Vec<u32> },
    /// `image` becomes the image file of `plan`, whose place or name is new.
    Move { image: PathBuf, plan: Plan },
    Discard { image: PathBuf },
    Extract { image: PathBuf, index: u32, to: PathBuf, paths: Vec<String> },
    Schedule { plan: Plan },
    Unschedule { plan: Plan },
    /// Model and size are what the user saw, to be sure that the number still means the same disk.
    Usb { disk: u32, model: String, size: u64 },
    Iso { file: PathBuf },
    /// Gets the WinPE add-on from Microsoft.
    AddOn,
    /// Downloads what the cloud copy needs.
    Tools { google: bool },
    /// Options of `cloud connect`, and the answers to its questions.
    Connect { options: Vec<String>, secrets: Vec<String> },
    Disconnect { cloud: String },
    Send { image: PathBuf, clouds: Vec<String> },
    Get { id: String, to: PathBuf, cloud: String },
    /// Removes one copy from the cloud.
    Forget { id: String, cloud: String },
}

impl Job {
    /// Command line, and the text for questions the program asks.
    fn command(&self) -> Answer<(Vec<OsString>, String)> {
        fn args(items: &[&dyn AsRef<std::ffi::OsStr>]) -> Vec<OsString> {
            items.iter().map(|i| i.as_ref().to_owned()).collect()
        }
        let mut answer = String::new();
        let list = match self {
            Job::Backup { plan } => plan.args("backup"),
            Job::Verify { image } => args(&[&"verify", image]),
            Job::Compact { image } => args(&[&"compact", image]),
            Job::Delete { image, indexes } => {
                let mut list = args(&[&"delete", image]);
                list.extend(indexes.iter().map(|index| format!("--index={index}").into()));
                list
            }
            Job::Move { image, plan } => {
                let mut list = plan.schedule_args("move");
                list.extend(args(&[&"--from", image]));
                list
            }
            Job::Discard { image } => {
                answer = "DELETE\n".into();
                args(&[&"discard", image])
            }
            Job::Extract { image, index, to, paths } => {
                let mut list = args(&[&"extract", image, &"--index", &index.to_string(), &"--to", to, &"--"]);
                list.extend(paths.iter().map(OsString::from));
                list
            }
            Job::Schedule { plan } => plan.schedule_args("schedule"),
            Job::Unschedule { plan } => args(&[&"unschedule", &plan.id_arg()]),
            Job::Usb { disk, model, size } => {
                let now = disk::find_disk(*disk).map_err(text)?;
                if now.model != *model || now.size != *size {
                    return Err("the disks have changed; choose the USB disk again".into());
                }
                answer = format!("ERASE DISK {disk}\n");
                args(&[&"usb", &"--disk", &disk.to_string()])
            }
            Job::Iso { file } => args(&[&"iso", file]),
            Job::AddOn => args(&[&"add-on"]),
            Job::Tools { google: false } => args(&[&"cloud", &"tools"]),
            Job::Tools { google: true } => args(&[&"cloud", &"tools", &"--google"]),
            Job::Connect { options, secrets } => {
                answer = secrets.join("\n") + "\n";
                let mut list = args(&[&"cloud", &"connect"]);
                list.extend(options.iter().map(OsString::from));
                list
            }
            Job::Disconnect { cloud } => args(&[&"cloud", &"disconnect", cloud]),
            Job::Send { image, clouds } => {
                let mut list = args(&[&"cloud", &"send", image]);
                list.extend(clouds.iter().map(|kind| format!("--cloud={kind}").into()));
                list
            }
            Job::Get { id, to, cloud } => args(&[&"cloud", &"get", id, &"--to", to, &"--cloud", cloud]),
            Job::Forget { id, cloud } => args(&[&"cloud", &"delete", id, &"--cloud", cloud]),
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

    let exe = std::env::current_exe().map_err(text)?.with_file_name("AWBack.exe");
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
        if let Job::Backup { plan } | Job::Move { plan, .. } = &job
            && !ok
            && let Ok(image) = backup::image_path(&plan.to, &plan.id)
        {
            // What is left of a first backup or a move that did not finish.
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

const MESSAGE_WIDTH: f64 = 460.0;

/// Shows the text after `--message`, which a scheduled backup that failed passes; false without one.
fn take_message(app: &AppHandle, args: &[String]) -> bool {
    let Some(at) = args.iter().position(|arg| arg == "--message") else { return false };
    let state = app.state::<App>();
    state.messages.lock().unwrap().extend(args.get(at + 1).cloned());
    if app.get_webview_window("message").is_some() {
        let _ = app.emit("message", ());
        return true;
    }
    let app = app.clone();
    // On the main thread it would wait for itself.
    std::thread::spawn(move || {
        let _ = tauri::WebviewWindowBuilder::new(&app, "message", tauri::WebviewUrl::App("message.html".into()))
            .title("AWBack")
            .inner_size(MESSAGE_WIDTH, 240.0)
            .resizable(false)
            .decorations(false)
            .shadow(true)
            .always_on_top(true)
            .focused(false)
            .visible(false)
            .build();
    });
    true
}

fn show(app: &AppHandle) {
    *app.state::<App>().only_message.lock().unwrap() = false;
    let window = app.get_webview_window("main").unwrap();
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit("shown", ());
}

/// False, with a note in the window, while a job is running.
fn may_quit(app: &AppHandle) -> bool {
    let busy = app.state::<App>().job.lock().unwrap().is_some();
    if busy {
        let _ = app.emit("close-refused", ());
    }
    !busy
}

fn set_tray_menu(app: &AppHandle, english: bool) -> tauri::Result<()> {
    let (open, quit) = if english { ("Open AWBack", "Quit") } else { ("باز کردن AWBack", "خروج") };
    let open = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    app.tray_by_id(TRAY).unwrap().set_menu(Some(Menu::with_items(app, &[&open, &quit])?))
}

const TRAY: &str = "tray";

/// The icon next to the clock. Its menu comes with the language, which the page knows.
fn add_tray(app: &tauri::App) -> tauri::Result<()> {
    TrayIconBuilder::with_id(TRAY)
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("AWBack")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id() == "quit" && may_quit(app) {
                app.exit(0);
            } else {
                show(app);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// The program was called wimback until 2026-12-28; its list of backups moves to the new name.
fn take_over_old_data() {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let (old, new) = (folder.join(r"ir.wimback.gui\EBWebView"), folder.join(r"ir.awback.gui\EBWebView"));
    if old.exists() && !new.exists() {
        let _ = fs::create_dir_all(new.parent().unwrap());
        let _ = fs::rename(old, new);
    }
}

fn main() {
    take_over_old_data();
    tauri::Builder::default()
        // First, so that a second start only shows the window of the first one.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !take_message(app, &args) {
                show(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            drives, backups, files, clouds, cloud_tools, cloud_copies, show_folder, open_repository, shutdown, opens_at_logon,
            set_open_at_logon, defender_excluded, set_defender_exclusion, stay_after_close, use_language, messages, show_message,
            close_message, start, cancel
        ])
        .setup(|app| {
            add_tray(app)?;
            let args: Vec<String> = std::env::args().collect();
            if take_message(app.handle(), &args) {
                *app.state::<App>().only_message.lock().unwrap() = true;
            } else if !args.iter().any(|arg| arg == "--hidden") {
                show(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "message" {
                if let tauri::WindowEvent::Destroyed = event {
                    let state = window.state::<App>();
                    state.messages.lock().unwrap().clear();
                    if *state.only_message.lock().unwrap() {
                        window.app_handle().exit(0);
                    }
                }
            } else if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if *window.state::<App>().stay.lock().unwrap() {
                    api.prevent_close();
                    let _ = window.hide();
                } else if !may_quit(window.app_handle()) {
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("could not start the window");
}
