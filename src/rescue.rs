//! The window of the recovery disk, in Persian or English: choose a backup, choose where it goes, confirm, watch.
//! Everything works with the arrow keys and Enter alone. The work is done by `AWBack restore`, like in the console.

use crate::backup::FOLDERS;
use crate::canvas::{Align, Canvas, Rect, load_fonts, mix};
use crate::disk::{self, wide};
use crate::restore::{self, Refusal, Target};
use crate::{tool, wim};
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// The dark colours of the main window.
const CANVAS: u32 = 0x07080b;
const PANEL: u32 = 0x0d0e13;
const RAISED: u32 = 0x181a22;
const LINE: u32 = 0x2a2d38;
const TEXT: u32 = 0xeceef4;
const TEXT_2: u32 = 0xa3a7b5;
const TEXT_3: u32 = 0x888da1;
const BLUE: u32 = 0x4fd3ee;
const GREEN: u32 = 0x46d99c;
const RED: u32 = 0xff6b6b;

const SIDE: f32 = 300.0;
const GAP: f32 = 10.0;
const KEY_DIGITS: usize = 48;

/// One backup of a drive.
struct Backup {
    image: PathBuf,
    index: u32,
    time: String,
    /// Such as "C: of PC".
    description: String,
    bytes: u64,
}

#[derive(Default)]
struct Found {
    backups: Vec<Backup>,
    /// Drives that BitLocker has not opened.
    locked: Vec<(char, u64)>,
    folder_backups: usize,
    unreadable: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Partition(char),
    Disk(u32),
}

struct Choice {
    place: Place,
    title: String,
    details: String,
    tag: &'static str,
    refusal: Option<String>,
}

struct DiskView {
    title: String,
    /// Drive letter, if there is one, and size.
    parts: Vec<(Option<char>, u64)>,
    choices: Vec<Choice>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Check,
    Erase,
    Files,
    Boot,
}

#[derive(Default)]
struct Progress {
    stage: Stage,
    percent: Option<u32>,
    details: String,
    since: Option<Instant>,
    cancelled: bool,
}

/// A running program, and whether the user stopped it. Under one lock, so that a program that ends at
/// the moment it is stopped counts as stopped, too.
type Running = Mutex<(Option<Child>, bool)>;

enum Page {
    Busy(&'static str),
    Backups,
    Unlock { letter: char, key: String, error: bool },
    Targets,
    Confirm { agreed: bool },
    Running(Progress),
    Done,
    Failed { erased: bool, error: String },
}

enum Event {
    Found(Found),
    Targets(Result<Vec<DiskView>>),
    Locked(char),
    Line(String),
    End(Result<()>),
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Backup(usize),
    Drive(char),
    UseKey,
    UsePassword,
    Target(usize, usize),
    Agree,
    Start,
    Cancel,
    Back,
    Search,
    Console,
    Reboot,
    Shutdown,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Row,
    Button,
    /// The one button that the page is about.
    Main,
    Check(bool),
}

struct Item {
    action: Action,
    look: Look,
    title: String,
    details: String,
    tag: &'static str,
    enabled: bool,
}

enum Block {
    Item(Item),
    Heading(String),
    Note(String, u32),
    /// Output of a tool, in English.
    Output(String),
    Disk(usize),
    Key,
    Progress,
}

struct View {
    title: String,
    lead: String,
    blocks: Vec<Block>,
}

struct App {
    window: HWND,
    winpe: bool,
    events: (Sender<Event>, Receiver<Event>),
    page: Page,
    found: Found,
    backup: usize,
    disks: Vec<DiskView>,
    target: (usize, usize),
    /// The check of the image file, which may be stopped.
    check: Arc<Running>,
    focus: usize,
    /// How far the page is scrolled, and whether the next drawing has to bring the focus into view.
    scroll: f32,
    reveal: bool,
    hits: Vec<(Rect, usize)>,
    scale: f32,
    /// Of the window, in units of the design.
    width: f32,
    started: Instant,
}

/* ---------- text ---------- */

/// Set once, before the window opens.
static ENGLISH: AtomicBool = AtomicBool::new(false);

fn english() -> bool {
    ENGLISH.load(Relaxed)
}

fn t(persian: &'static str, english_text: &'static str) -> &'static str {
    if english() { english_text } else { persian }
}

/// Like `format!`, with the text in Persian and in English.
macro_rules! say {
    ($persian:literal, $english:literal $(, $value:expr)*) => {
        if english() { format!($english $(, $value)*) } else { format!($persian $(, $value)*) }
    };
}

fn own_digits(s: &str) -> String {
    if english() { s.into() } else { persian_digits(s) }
}

fn persian_digits(s: &str) -> String {
    s.chars().map(|c| c.to_digit(10).and_then(|d| char::from_u32('۰' as u32 + d)).unwrap_or(c)).collect()
}

/// Keeps a path, a drive letter or a name in English in one piece within Persian text. The last mark keeps
/// a number that follows out of it.
fn ltr(s: &str) -> String {
    if english() { s.into() } else { format!("\u{200e}{s}\u{200e}\u{200f}") }
}

fn size(bytes: u64) -> String {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    let (value, unit) = match gb {
        1000.0.. => (gb / 1024.0, t("ترابایت", "TB")),
        1.0.. => (gb, t("گیگابایت", "GB")),
        _ => (gb * 1024.0, t("مگابایت", "MB")),
    };
    let text = if value < 100.0 { format!("{value:.1}") } else { format!("{value:.0}") };
    let text = text.trim_end_matches(".0");
    if english() { format!("{text} {unit}") } else { format!("{} {unit}", persian_digits(text).replace('.', "٫")) }
}

/// The name of a backup is its local time, such as "2026-12-27 20:00:01".
fn time_text(name: &str) -> String {
    let text = if english() { english_time(name) } else { persian_time(name) };
    text.unwrap_or_else(|| ltr(name))
}

/// Year, month, day, days since 0000-03-01 of the Gregorian calendar (a Wednesday), and the time.
fn parse_time(name: &str) -> Option<(i64, i64, i64, i64, &str)> {
    let (date, time) = name.split_once(' ')?;
    let mut date = date.splitn(3, '-').map(|n| n.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let time = time.get(..5)?;
    // The year is taken to begin in March.
    let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1;
    Some((year, month, day, days, time))
}

fn english_time(name: &str) -> Option<String> {
    let (year, month, day, days, time) = parse_time(name)?;
    let weekday = ["Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday"][days.rem_euclid(7) as usize];
    let months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    Some(format!("{weekday}, {} {day}, {year}, {time}", months.get(month as usize - 1)?))
}

fn persian_time(name: &str) -> Option<String> {
    let (.., days, time) = parse_time(name)?;
    let weekday = ["چهارشنبه", "پنجشنبه", "جمعه", "شنبه", "یکشنبه", "دوشنبه", "سه‌شنبه"][days.rem_euclid(7) as usize];
    // The Persian leap years repeat every 33 years between 1343 and 1472 (1964 to 2093). 1343 began on 1964-03-21.
    let mut left = days - (365 * 1964 + 1964 / 4 - 1964 / 100 + 1964 / 400 + 20);
    let mut persian_year = 1343;
    loop {
        let length = if [1, 5, 9, 13, 17, 22, 26, 30].contains(&(persian_year % 33)) { 366 } else { 365 };
        if left < length {
            break;
        }
        left -= length;
        persian_year += 1;
    }
    if left < 0 {
        return None;
    }
    let (month, day) = if left < 186 { (left / 31, left % 31) } else { (6 + (left - 186) / 30, (left - 186) % 30) };
    let months = ["فروردین", "اردیبهشت", "خرداد", "تیر", "مرداد", "شهریور", "مهر", "آبان", "آذر", "دی", "بهمن", "اسفند"];
    let text = format!("{weekday} {} {} {persian_year}، ساعت {time}", day + 1, months[month as usize]);
    Some(persian_digits(&text))
}

fn refusal(error: &anyhow::Error) -> String {
    match error.downcast_ref::<Refusal>() {
        Some(Refusal::RunningWindows) => t("ویندوزی که الان روشن است روی آن است", "the running Windows is on it").into(),
        Some(Refusal::HasImage) => t("خود فایل پشتیبان روی آن است", "the backup file itself is on it").into(),
        Some(Refusal::NotBasic(_)) => t("پارتیشن معمولی یک دیسک GPT نیست", "not a normal partition of a GPT disk").into(),
        Some(Refusal::NoEfi) => {
            t("این دیسک پارتیشن راه‌اندازی (EFI) ندارد؛ کل دیسک را انتخاب کنید", "this disk has no boot partition (EFI); choose the whole disk").into()
        }
        Some(Refusal::TooSmall { needs, .. }) => say!("جا کم است؛ این پشتیبان {} جا می‌خواهد", "too small; this backup needs {}", size(*needs)),
        None => ltr(&error.to_string()),
    }
}

/// Reads "Verifying file data: 12 GiB of 157 GiB (7%) done" and the like.
fn percent(line: &str) -> Option<(u32, String)> {
    let (rest, percent) = line.rsplit_once(" (")?;
    let percent = percent.split_once("%)")?.0.parse().ok()?;
    let words: Vec<_> = rest.rsplit_once(": ").map_or(rest, |(_, amounts)| amounts).split(' ').collect();
    let unit = |unit: &str| match unit {
        "bytes" => t("بایت", "bytes"),
        "KiB" => t("کیلوبایت", "KB"),
        "MiB" => t("مگابایت", "MB"),
        "GiB" => t("گیگابایت", "GB"),
        _ => t("ترابایت", "TB"),
    };
    let details = match words[..] {
        [done, from, "of", all, to] if from == to => say!("{done} از {all} {}", "{done} of {all} {}", unit(to)),
        [done, from, "of", all, to] => say!("{done} {} از {all} {}", "{done} {} of {all} {}", unit(from), unit(to)),
        [done, "of", all] => say!("{done} از {all} فایل", "{done} of {all} files"),
        _ => String::new(),
    };
    Some((percent, own_digits(&details)))
}

/* ---------- work in the background ---------- */

fn search() -> Found {
    let mut found = Found::default();
    for v in disk::volumes() {
        if disk::is_locked(v.letter) {
            // The size of a locked drive is not known to Windows, only that of its partition.
            let part = v.place.and_then(|(d, p)| disk::find_disk(d).ok()?.parts.into_iter().find(|x| x.number == p));
            found.locked.push((v.letter, part.map_or(0, |p| p.size)));
        }
    }
    for image in restore::find_images() {
        let Ok(images) = wim::images(&image) else {
            found.unreadable.push(image);
            continue;
        };
        for i in images {
            if i.description.starts_with(FOLDERS) {
                found.folder_backups += 1;
            } else {
                let (index, time, description, bytes) = (i.index, i.name, i.description, i.bytes);
                found.backups.push(Backup { image: image.clone(), index, time, description, bytes });
            }
        }
    }
    found.backups.sort_by(|a, b| b.time.cmp(&a.time));
    found
}

fn windows_is_here() -> &'static str {
    t("ویندوز این‌جاست", "Windows is here")
}

fn targets(image: &Path, index: u32, bytes: u64) -> Result<Vec<DiskView>> {
    let is_windows = restore::has_windows(image, index)?;
    let volumes = disk::volumes();
    let check = |target: Result<Target>| {
        target.and_then(|t| restore::check_target(&t, image, bytes, is_windows)).err().map(|e| refusal(&e))
    };
    let mut views = vec![];
    for d in disk::disks() {
        let on_disk: Vec<_> = volumes.iter().filter(|v| v.place.is_some_and(|p| p.0 == d.number)).collect();
        // The recovery disk itself, see `make_usb`.
        if d.is_usb_or_vhd() && on_disk.iter().any(|v| v.label == "AWBACK" && v.fs == "FAT32") {
            continue;
        }
        let mut choices: Vec<_> = on_disk
            .iter()
            .map(|v| {
                let letter = ltr(&format!("{}:", v.letter));
                let locked = disk::is_locked(v.letter);
                let part = d.parts.iter().find(|p| Some((d.number, p.number)) == v.place);
                let all = size(part.map_or(v.size, |p| p.size));
                Choice {
                    place: Place::Partition(v.letter),
                    title: if v.label.is_empty() {
                        say!("فقط درایو {letter}", "Only drive {letter}")
                    } else {
                        say!("فقط درایو {letter} با نام {}", "Only drive {letter}, named {}", ltr(&v.label))
                    },
                    details: if v.fs.is_empty() { all } else { say!("{all}، {} خالی", "{all}, {} free", size(v.free)) },
                    tag: if locked {
                        t("قفل BitLocker", "BitLocker lock")
                    } else if Path::new(&format!(r"{}:\Windows\System32", v.letter)).exists() {
                        windows_is_here()
                    } else {
                        ""
                    },
                    refusal: check(restore::partition_target(v.letter)),
                }
            })
            .collect();
        choices.push(Choice {
            place: Place::Disk(d.number),
            title: t("کل این دیسک", "This whole disk").into(),
            details: t("برای دیسک نو؛ همه پارتیشن‌ها پاک و از نو ساخته می‌شوند", "For a new disk; all partitions are erased and made again").into(),
            tag: "",
            refusal: check(disk::find_disk(d.number).map(Target::WholeDisk)),
        });
        let letter = |number| on_disk.iter().find(|v| v.place == Some((d.number, number))).map(|v| v.letter);
        views.push(DiskView {
            title: say!("دیسک {}: {}، {}", "Disk {}: {}, {}", own_digits(&d.number.to_string()), ltr(&d.model), size(d.size)),
            parts: d.parts.iter().map(|p| (letter(p.number), p.size)).collect(),
            choices,
        });
    }
    Ok(views)
}

/// Runs a program, passes on its lines and gives the last ones as the error if it fails.
fn follow(mut command: Command, input: &str, running: &Running, line: impl Fn(String)) -> Result<()> {
    let (mut output, writer) = std::io::pipe()?;
    let mut process = command.stdin(Stdio::piped()).stdout(writer.try_clone()?).stderr(writer).spawn()?;
    // The pipe ends only when nobody can write to it any more, this function included.
    drop(command);
    process.stdin.take().context("no stdin")?.write_all(input.as_bytes())?;
    *running.lock().unwrap() = (Some(process), false);

    let (mut buffer, mut text, mut kept) = ([0; 4096], vec![], Vec::<String>::new());
    while let Ok(n @ 1..) = output.read(&mut buffer) {
        for part in buffer[..n].split_inclusive(|b| matches!(b, b'\r' | b'\n')) {
            text.extend_from_slice(part);
            if !matches!(part.last(), Some(b'\r' | b'\n')) {
                continue;
            }
            let one = String::from_utf8_lossy(&text).trim().to_string();
            text.clear();
            if !one.is_empty() {
                if percent(&one).is_none() {
                    kept.push(one.clone());
                }
                line(one);
            }
        }
    }
    let (process, stopped) = std::mem::take(&mut *running.lock().unwrap());
    let status = process.context("the program is gone")?.wait()?;
    if stopped || !status.success() {
        bail!("{}", kept[kept.len().saturating_sub(8)..].join("\r\n"));
    }
    Ok(())
}

/* ---------- the window ---------- */

impl App {
    fn work(&self, job: impl FnOnce(&dyn Fn(Event)) + Send + 'static) {
        let (sender, window) = (self.events.0.clone(), self.window as usize);
        std::thread::spawn(move || {
            job(&|event| {
                let _ = sender.send(event);
                unsafe { PostMessageW(window as HWND, WM_APP, 0, 0) };
            })
        });
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        (self.focus, self.scroll, self.reveal) = (0, 0.0, true);
    }

    fn search(&mut self) {
        self.go(Page::Busy(t("در حال جست‌وجوی پشتیبان‌ها…", "Looking for backups…")));
        self.work(|send| send(Event::Found(search())));
    }

    fn choice(&self) -> &Choice {
        &self.disks[self.target.0].choices[self.target.1]
    }

    fn receive(&mut self) {
        while let Ok(event) = self.events.1.try_recv() {
            match event {
                Event::Found(found) => {
                    self.found = found;
                    self.go(Page::Backups);
                }
                Event::Locked(letter) => self.go(Page::Unlock { letter, key: String::new(), error: true }),
                Event::Targets(Ok(disks)) => {
                    self.disks = disks;
                    self.go(Page::Targets);
                    // The present Windows is what people want to replace nearly always.
                    let windows = |item: &Item| item.enabled && item.tag == windows_is_here();
                    self.focus = self.items().iter().filter(|i| i.enabled).position(windows).unwrap_or(0);
                }
                Event::Targets(Err(e)) => self.go(Page::Failed { erased: false, error: format!("{e:#}") }),
                Event::Line(line) => self.progress(&line),
                Event::End(result) => {
                    let Page::Running(Progress { stage, cancelled, .. }) = self.page else { continue };
                    let erased = stage != Stage::Check;
                    match result {
                        Ok(()) => self.go(Page::Done),
                        Err(_) if cancelled => self.go(Page::Confirm { agreed: false }),
                        Err(e) => self.go(Page::Failed { erased, error: format!("{e:#}") }),
                    }
                }
            }
        }
    }

    fn progress(&mut self, line: &str) {
        let Page::Running(p) = &mut self.page else { return };
        let stage = if line.starts_with("ALL ") {
            Stage::Erase
        } else if ["Creating files", "Extracting file data", "Applying metadata"].iter().any(|s| line.starts_with(s)) {
            Stage::Files
        } else if line.starts_with("Done applying") {
            Stage::Boot
        } else {
            p.stage
        };
        if stage != p.stage {
            *p = Progress { stage, ..Default::default() };
        }
        if let Some((percent, details)) = percent(line) {
            // The files come in three rounds, and only the data takes long.
            let data = line.starts_with("Extracting") || line.starts_with("Verifying");
            if !data {
                (p.percent, p.since) = (None, None);
            } else {
                p.percent = Some(percent);
                p.since.get_or_insert_with(Instant::now);
            }
            p.details = details;
        }
    }

    fn start(&mut self) {
        let Backup { image, index, .. } = &self.found.backups[self.backup];
        let (image, index, check) = (image.clone(), index.to_string(), self.check.clone());
        let (option, value, words) = match self.choice().place {
            Place::Partition(letter) => ("--partition", letter.to_string(), format!("ERASE {letter}\n")),
            Place::Disk(number) => ("--disk", number.to_string(), format!("ERASE DISK {number}\n")),
        };
        self.go(Page::Running(Progress::default()));
        self.work(move |send| {
            let line = |line| send(Event::Line(line));
            let result = (|| {
                // As a step of its own, because it is one program that can be stopped safely.
                follow(wim::command(&[OsStr::new("verify"), image.as_os_str()])?, "", &check, line)?;
                let mut command = Command::new(std::env::current_exe()?);
                command.arg("restore").arg("--image").arg(&image);
                command.args(["--index", &index, option, &value, "--no-verify"]);
                // Out of reach of the cancel button.
                follow(command, &words, &Running::default(), line)
            })();
            send(Event::End(result));
        });
    }

    fn unlock(&mut self, letter: char, key: Option<String>) {
        self.go(Page::Busy(t("در حال باز کردن قفل…", "Unlocking…")));
        self.work(move |send| {
            let drive = format!("{letter}:");
            let _ = match key {
                Some(key) => {
                    let groups: Vec<_> = (0..KEY_DIGITS).step_by(6).map(|i| &key[i..i + 6]).collect();
                    tool("manage-bde", &["-unlock", &drive, "-RecoveryPassword", &groups.join("-")])
                }
                // manage-bde asks for the password itself, in a window of its own.
                None => Command::new("manage-bde")
                    .args(["-unlock", &drive, "-Password"])
                    .creation_flags(CREATE_NEW_CONSOLE)
                    .status()
                    .map(drop)
                    .map_err(Into::into),
            };
            send(if disk::is_locked(letter) { Event::Locked(letter) } else { Event::Found(search()) });
        });
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Backup(i) => {
                self.backup = i;
                let Backup { image, index, bytes, .. } = &self.found.backups[i];
                let (image, index, bytes) = (image.clone(), *index, *bytes);
                self.go(Page::Busy(t("در حال خواندن پشتیبان و دیسک‌ها…", "Reading the backup and the disks…")));
                self.work(move |send| send(Event::Targets(targets(&image, index, bytes))));
            }
            Action::Drive(letter) => self.go(Page::Unlock { letter, key: String::new(), error: false }),
            Action::UseKey | Action::UsePassword => {
                if let Page::Unlock { letter, key, .. } = &self.page {
                    let (letter, key) = (*letter, (action == Action::UseKey).then(|| key.clone()));
                    self.unlock(letter, key);
                }
            }
            Action::Target(disk, choice) => {
                self.target = (disk, choice);
                self.go(Page::Confirm { agreed: false });
            }
            Action::Agree => {
                if let Page::Confirm { agreed } = &mut self.page {
                    *agreed = !*agreed;
                }
            }
            Action::Start => self.start(),
            Action::Cancel => {
                // Only the check can be stopped: from the erasing on, the disk would be left half done.
                if let (Page::Running(p), (Some(process), stopped)) = (&mut self.page, &mut *self.check.lock().unwrap()) {
                    let _ = process.kill();
                    (*stopped, p.cancelled) = (true, true);
                }
            }
            Action::Back => match self.page {
                Page::Unlock { .. } | Page::Targets => self.go(Page::Backups),
                Page::Confirm { .. } => self.go(Page::Targets),
                Page::Failed { .. } => self.search(),
                _ => {}
            },
            Action::Search => self.search(),
            Action::Console => {
                let hint = "echo The same in text: AWBack restore & echo Type exit to go back to the window.";
                let _ = Command::new("cmd").args(["/k", hint]).creation_flags(CREATE_NEW_CONSOLE).spawn();
            }
            Action::Reboot => drop(tool("wpeutil", &["reboot"])),
            Action::Shutdown => drop(tool("wpeutil", &["shutdown"])),
            Action::Close => drop(unsafe { DestroyWindow(self.window) }),
        }
    }

    fn view(&self) -> View {
        let item = |action, look, title: &str| {
            Item { action, look, title: title.into(), details: String::new(), tag: "", enabled: true }
        };
        let button = |action, title: &str| Block::Item(item(action, Look::Button, title));
        let main = |action, title: &str| Block::Item(item(action, Look::Main, title));
        let mut blocks = vec![];
        let (title, lead) = match &self.page {
            Page::Busy(title) => {
                blocks.push(Block::Progress);
                (title.to_string(), String::new())
            }
            Page::Backups => {
                let Found { backups, locked, folder_backups, unreadable } = &self.found;
                for (i, b) in backups.iter().enumerate() {
                    let from = match b.description.split_once(": of ") {
                        Some((drive, computer)) => say!("درایو {} از رایانه {}", "Drive {} of the computer {}", ltr(&format!("{drive}:")), ltr(computer)),
                        None => ltr(&b.description),
                    };
                    blocks.push(Block::Item(Item {
                        title: time_text(&b.time),
                        details: say!("{from}، {}، در {}", "{from}, {}, in {}", size(b.bytes), ltr(&b.image.display().to_string())),
                        tag: if i == 0 { t("تازه‌ترین", "Latest") } else { "" },
                        ..item(Action::Backup(i), Look::Row, "")
                    }));
                }
                for (letter, bytes) in locked {
                    blocks.push(Block::Item(Item {
                        title: say!("باز کردن قفل درایو {}", "Unlock drive {}", ltr(&format!("{letter}:"))),
                        details: say!("{}؛ فقط اگر پشتیبان روی آن است", "{}; only if the backup is on it", size(*bytes)),
                        tag: t("قفل BitLocker", "BitLocker lock"),
                        ..item(Action::Drive(*letter), Look::Row, "")
                    }));
                }
                for image in unreadable {
                    blocks.push(Block::Note(say!("این فایل خوانده نشد: {}", "This file could not be read: {}", ltr(&image.display().to_string())), RED));
                }
                if *folder_backups > 0 {
                    let text = t(
                        "پشتیبان پوشه‌ها این‌جا نیست؛ فایل‌های آن را در ویندوز با خود برنامه بیرون بیاورید.",
                        "Backups of folders are not shown here; restore their files in Windows, with the program itself.",
                    );
                    blocks.push(Block::Note(text.into(), TEXT_3));
                }
                blocks.push(button(Action::Search, t("جست‌وجوی دوباره", "Search again")));
                if backups.is_empty() {
                    let lead = if locked.is_empty() {
                        t("دیسک پشتیبان را وصل کنید و دوباره جست‌وجو کنید.", "Connect the backup disk and search again.")
                    } else {
                        t("اگر پشتیبان روی یکی از این درایوهاست، اول قفل آن را باز کنید.", "If the backup is on one of these drives, unlock it first.")
                    };
                    (t("پشتیبانی پیدا نشد", "No backup was found").into(), lead.into())
                } else {
                    (t("کدام پشتیبان برگردد؟", "Which backup should be restored?").into(), t("تا وقتی در پایان تأیید نکنید، چیزی پاک نمی‌شود.", "Nothing is erased until you confirm it at the end.").into())
                }
            }
            Page::Unlock { letter, key, error } => {
                blocks.push(Block::Key);
                if *error {
                    blocks.push(Block::Note(t("قفل باز نشد. کلید یا رمز را دوباره وارد کنید.", "The drive was not unlocked. Enter the key or the password again.").into(), RED));
                }
                blocks.push(Block::Item(Item {
                    enabled: key.len() == KEY_DIGITS && !wrong_group(key),
                    ..item(Action::UseKey, Look::Main, t("باز کن", "Unlock"))
                }));
                blocks.push(button(Action::UsePassword, t("کلید ندارم، رمز دارم", "I have the password, not the key")));
                blocks.push(button(Action::Back, t("برگشت", "Back")));
                let lead = t("کلید بازیابی ۴۸ رقمی BitLocker را با کلیدهای عدد بزنید. خط تیره لازم نیست.", "Type the 48 digits of the BitLocker recovery key. The dashes are not needed.");
                (say!("باز کردن قفل درایو {}", "Unlock drive {}", ltr(&format!("{letter}:"))), lead.into())
            }
            Page::Targets => {
                for (d, view) in self.disks.iter().enumerate() {
                    blocks.push(Block::Heading(view.title.clone()));
                    blocks.push(Block::Disk(d));
                    for (c, choice) in view.choices.iter().enumerate() {
                        blocks.push(Block::Item(Item {
                            details: choice.refusal.as_ref().unwrap_or(&choice.details).clone(),
                            tag: choice.tag,
                            enabled: choice.refusal.is_none(),
                            ..item(Action::Target(d, c), Look::Row, &choice.title)
                        }));
                    }
                }
                blocks.push(button(Action::Back, t("برگشت", "Back")));
                let lead = t("قسمت قرمز هر دیسک همان است که پاک می‌شود. حرف درایوها این‌جا شاید با ویندوز فرق کند؛ به نام و اندازه نگاه کنید.", "The red part of a disk is what will be erased. Drive letters may differ from those in Windows; look at the names and sizes.");
                (t("کجا برگردد؟", "Where should it go?").into(), lead.into())
            }
            Page::Confirm { agreed } => {
                let (disk, choice) = (&self.disks[self.target.0], self.choice());
                blocks.push(Block::Heading(disk.title.clone()));
                blocks.push(Block::Disk(self.target.0));
                let (lead, agree) = match choice.place {
                    Place::Partition(letter) => {
                        let letter = ltr(&format!("{letter}:"));
                        let keep = t("پارتیشن‌های دیگر همین دیسک دست نمی‌خورند.", "The other partitions of this disk are not touched.");
                        let lead = say!(
                            "همه فایل‌های درایو {letter} پاک می‌شود و پشتیبان جای آن می‌نشیند. {keep}",
                            "All files on drive {letter} will be erased and replaced by the backup. {keep}"
                        );
                        (lead, say!("می‌دانم همه فایل‌های درایو {letter} پاک می‌شود", "I know that all files on drive {letter} will be erased"))
                    }
                    Place::Disk(_) => (
                        t("همه پارتیشن‌ها و فایل‌های این دیسک پاک می‌شود و پشتیبان جای آن می‌نشیند.", "All partitions and files on this disk will be erased and replaced by the backup.").into(),
                        t("می‌دانم همه چیز روی این دیسک پاک می‌شود", "I know that everything on this disk will be erased").into(),
                    ),
                };
                blocks.push(Block::Item(item(Action::Agree, Look::Check(*agreed), &agree)));
                blocks.push(Block::Item(Item { enabled: *agreed, ..item(Action::Start, Look::Main, t("پاک کن و برگردان", "Erase and restore")) }));
                blocks.push(button(Action::Back, t("برگشت", "Back")));
                (t("این قسمت پاک می‌شود", "This part will be erased").into(), lead)
            }
            Page::Running(p) => {
                blocks.push(Block::Progress);
                let careful = t("رایانه را خاموش نکنید و دیسک‌ها را جدا نکنید.", "Do not turn the computer off or remove a disk.");
                let (title, lead) = match p.stage {
                    Stage::Check => (t("بررسی سلامت پشتیبان", "Checking the backup"), t("هنوز چیزی پاک نشده است و می‌توانید لغو کنید.", "Nothing has been erased yet, and you can cancel.")),
                    Stage::Erase => (t("پاک کردن مقصد", "Erasing the destination"), careful),
                    Stage::Files => (t("برگرداندن فایل‌ها", "Restoring files"), careful),
                    Stage::Boot => (t("آماده کردن راه‌اندازی", "Preparing the start of Windows"), careful),
                };
                if p.stage == Stage::Check {
                    blocks.push(button(Action::Cancel, t("لغو", "Cancel")));
                }
                (title.into(), lead.into())
            }
            Page::Done => {
                if self.winpe {
                    blocks.push(main(Action::Reboot, t("راه‌اندازی دوباره", "Restart")));
                }
                (t("بازیابی تمام شد", "The restore is done").into(), t("فلش را جدا کنید و رایانه را دوباره راه بیندازید.", "Remove the USB disk and restart the computer.").into())
            }
            Page::Failed { erased, error } => {
                blocks.push(Block::Output(error.clone()));
                blocks.push(main(Action::Back, t("از اول", "Start over")));
                let lead = if *erased {
                    t("مقصد پاک شده ولی بازیابی کامل نشده است. پشتیبان سر جایش است؛ دوباره امتحان کنید.", "The destination was erased, but the restore is not complete. The backup is still there; try again.")
                } else {
                    t("چیزی پاک نشده است.", "Nothing was erased.")
                };
                (t("بازیابی انجام نشد", "The restore failed").into(), lead.into())
            }
        };
        View { title, lead, blocks }
    }

    fn side(&self) -> Vec<Item> {
        let actions: &[(Action, &str)] = if self.winpe {
            &[(Action::Console, t("خط فرمان", "Command line")), (Action::Reboot, t("راه‌اندازی دوباره", "Restart")), (Action::Shutdown, t("خاموش کردن", "Turn off"))]
        } else {
            &[(Action::Close, t("بستن", "Close"))]
        };
        // Turning the computer off now would leave a disk without Windows.
        let enabled = !matches!(self.page, Page::Running(_));
        let item = |&(action, title): &(Action, &str)| {
            Item { action, look: Look::Button, title: title.into(), details: String::new(), tag: "", enabled }
        };
        actions.iter().map(item).collect()
    }

    /// What the arrow keys go through: the page, then the panel at the side.
    fn items(&self) -> Vec<Item> {
        let page = self.view().blocks.into_iter().filter_map(|b| if let Block::Item(item) = b { Some(item) } else { None });
        page.chain(self.side()).collect()
    }

    fn enabled(&self) -> Vec<Action> {
        self.items().into_iter().filter(|i| i.enabled).map(|i| i.action).collect()
    }

    fn key(&mut self, key: VIRTUAL_KEY, repeated: bool) {
        let actions = self.enabled();
        let count = actions.len().max(1);
        self.reveal = true;
        match key {
            VK_DOWN | VK_TAB => self.focus = (self.focus + 1) % count,
            VK_UP => self.focus = (self.focus + count - 1) % count,
            // The panel is at the right in Persian and at the left in English.
            VK_RIGHT | VK_LEFT if (key == VK_RIGHT) == english() => self.focus = 0,
            VK_RIGHT | VK_LEFT => self.focus = count - self.side().iter().filter(|i| i.enabled).count().min(count),
            VK_RETURN | VK_SPACE if !repeated => {
                if let Some(action) = actions.get(self.focus) {
                    self.act(*action);
                }
            }
            VK_ESCAPE if !repeated => {
                let back = actions.iter().find(|a| matches!(a, Action::Back | Action::Cancel));
                back.copied().into_iter().for_each(|a| self.act(a));
            }
            VK_F5 if actions.contains(&Action::Search) => self.search(),
            _ => {}
        }
    }

    fn character(&mut self, c: u32) {
        let Page::Unlock { key, error, .. } = &mut self.page else { return };
        match char::from_u32(c) {
            Some(c @ '0'..='9') if key.len() < KEY_DIGITS => key.push(c),
            Some('\u{8}') => drop(key.pop()),
            _ => return,
        }
        *error = false;
        self.focus = 0;
    }

    fn hit(&self, at: LPARAM) -> Option<usize> {
        let (x, y) = ((at & 0xffff) as i16 as f32 / self.scale, (at >> 16 & 0xffff) as i16 as f32 / self.scale);
        let x = if english() { self.width - x } else { x };
        self.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, focus)| *focus)
    }

    /* ---------- drawing ---------- */

    fn paint(&mut self) {
        let mut paint = PAINTSTRUCT::default();
        let mut client = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut client);
            BeginPaint(self.window, &mut paint);
        }
        let (width, height) = (client.right.max(1), client.bottom.max(1));
        self.scale = (width as f32 / 1280.0).min(height as f32 / 800.0).max(1.0);
        let mut canvas = Canvas::new(paint.hdc, width, height, self.scale, english());
        self.width = width as f32 / self.scale;
        self.draw(&mut canvas, self.width, height as f32 / self.scale);
        canvas.show(paint.hdc);
        unsafe { EndPaint(self.window, &paint) };
    }

    fn tone(&self) -> u32 {
        match self.page {
            Page::Targets | Page::Confirm { .. } | Page::Failed { .. } => RED,
            Page::Done => GREEN,
            _ => BLUE,
        }
    }

    fn draw(&mut self, c: &mut Canvas, w: f32, h: f32) {
        self.hits.clear();
        c.rect(Rect::new(0.0, 0.0, w, h), 0.0, CANVAS);
        let page = Rect::new(12.0, 12.0, w - SIDE - 24.0, h - 24.0);
        c.rect(page, 18.0, PANEL);

        let view = self.view();
        let inner = page.inset(44.0, 34.0);
        c.text(&view.title, Rect { h: 48.0, ..inner }, 30.0, true, TEXT, Align::Start);
        let mut top = inner.y + 54.0;
        if !view.lead.is_empty() {
            let height = c.height(&view.lead, inner.w, 16.0);
            c.lines(&view.lead, Rect { y: top, h: height, ..inner }, 16.0, TEXT_2, Align::Start);
            top += height;
        }
        top += 22.0;
        let bottom = page.y + page.h - 24.0;

        let height = |block: &Block| match block {
            Block::Item(Item { look: Look::Row, .. }) => 70.0,
            Block::Item(_) => 52.0,
            Block::Heading(_) => 30.0,
            Block::Note(text, _) => c.height(text, inner.w, 15.0) + 4.0,
            Block::Output(text) => c.height(text, inner.w - 40.0, 14.0) + 32.0,
            Block::Disk(_) => 30.0,
            Block::Key => 74.0,
            Block::Progress => 170.0,
        };
        // Places without scrolling, from the top of the page's own part.
        let mut places = vec![];
        let (mut y, mut focus) = (0.0, 0);
        for block in &view.blocks {
            let height = height(block);
            let number = matches!(block, Block::Item(Item { enabled: true, .. })).then(|| {
                focus += 1;
                focus - 1
            });
            places.push((y, height, number));
            y += height + GAP;
        }
        let room = bottom - top;
        if self.reveal {
            if let Some((y, height, _)) = places.iter().find(|p| p.2 == Some(self.focus)) {
                // The first item brings what is above it into view, too.
                let above = if self.focus == 0 { 0.0 } else { y - 90.0 };
                self.scroll = self.scroll.min(above).max(y + height + GAP - room);
            }
            self.reveal = false;
        }
        self.scroll = self.scroll.min(y - GAP - room).max(0.0);

        c.clip(Some((top - 3.0, bottom + 3.0)));
        for (block, (y, height, number)) in view.blocks.iter().zip(&places) {
            let r = Rect::new(inner.x, top + y - self.scroll, inner.w, *height);
            if r.y > bottom || r.y + r.h < top {
                continue;
            }
            match block {
                Block::Item(item) => {
                    let r = if matches!(item.look, Look::Button | Look::Main) {
                        let width = (c.width(&item.title, 16.0, true) + 56.0).max(200.0);
                        Rect { x: r.x + r.w - width, w: width, ..r }
                    } else {
                        r
                    };
                    self.item(c, item, r, *number);
                }
                Block::Heading(text) => c.text(text, r, 16.0, true, TEXT_2, Align::Start),
                Block::Note(text, color) => c.lines(text, r, 15.0, *color, Align::Start),
                Block::Output(text) => {
                    c.rect(r, 12.0, RAISED);
                    c.lines(text, r.inset(20.0, 16.0), 14.0, TEXT_2, Align::Left);
                }
                Block::Disk(i) => self.disk(c, *i, r),
                Block::Key => self.recovery_key(c, r),
                Block::Progress => self.progress_bar(c, r),
            }
        }
        c.clip(None);
        if y - GAP > room {
            let bar = Rect::new(page.x + 14.0, top + self.scroll / y * room, 4.0, room * room / y);
            c.rect(bar, 2.0, LINE);
        }
        self.panel(c, Rect::new(w - SIDE, 12.0, SIDE - 12.0, h - 24.0), focus);
    }

    /// The panel with the four steps and what was chosen in them.
    fn panel(&mut self, c: &Canvas, r: Rect, first_focus: usize) {
        let inner = r.inset(20.0, 22.0);
        c.text("AWBack", Rect { h: 34.0, ..inner }, 24.0, true, TEXT, Align::Start);
        c.text(t("محیط نجات", "Rescue"), Rect { y: inner.y + 34.0, h: 24.0, ..inner }, 14.0, false, TEXT_3, Align::Start);

        let step = match self.page {
            Page::Busy(_) | Page::Backups | Page::Unlock { .. } => 0,
            Page::Targets => 1,
            Page::Confirm { .. } => 2,
            Page::Running(_) | Page::Failed { .. } => 3,
            Page::Done => 4,
        };
        let backup = || self.found.backups.get(self.backup).map(|b| time_text(&b.time));
        let target = || match self.choice().place {
            Place::Partition(letter) => say!("درایو {}", "Drive {}", ltr(&format!("{letter}:"))),
            Place::Disk(number) => say!("کل دیسک {}", "Whole disk {}", own_digits(&number.to_string())),
        };
        let steps = if english() { ["Backup", "Destination", "Confirm", "Restore"] } else { ["پشتیبان", "مقصد", "تأیید", "بازیابی"] };
        for (i, name) in steps.iter().enumerate() {
            let y = inner.y + 92.0 + 62.0 * i as f32;
            let dot = Rect::new(inner.x + inner.w - 30.0, y, 30.0, 30.0);
            if i < 3 {
                c.rect(Rect::new(dot.x + 14.0, y + 36.0, 2.0, 20.0), 1.0, LINE);
            }
            let color = if i == step { self.tone() } else { TEXT_3 };
            if i < step {
                c.rect(dot, 15.0, mix(CANVAS, GREEN, 0.2));
                c.tick(dot, GREEN);
            } else {
                c.rect(dot, 15.0, if i == step { color } else { LINE });
                let number = own_digits(&(i + 1).to_string());
                c.text(&number, dot, 15.0, true, if i == step { CANVAS } else { TEXT_2 }, Align::Center);
            }
            let text = Rect::new(inner.x, y, inner.w - 42.0, 30.0);
            c.text(name, text, 16.0, i == step, if i == step { TEXT } else { TEXT_2 }, Align::Start);
            let chosen = match i {
                0 if step > 0 => backup(),
                1 if step > 1 => Some(target()),
                _ => None,
            };
            if let Some(chosen) = chosen {
                c.text(&chosen, Rect { y: y + 27.0, h: 22.0, ..text }, 13.0, false, TEXT_3, Align::Start);
            }
        }

        let side = self.side();
        let mut y = inner.y + inner.h - 34.0 - side.len() as f32 * 54.0;
        for (i, item) in side.iter().enumerate() {
            let number = item.enabled.then_some(first_focus + i);
            self.item(c, item, Rect::new(inner.x, y, inner.w, 46.0), number);
            y += 54.0;
        }
        let keys = t("با ↑ و ↓ بروید، با Enter انتخاب کنید", "↑ and ↓ to move, Enter to choose");
        c.text(keys, Rect::new(inner.x, y + 4.0, inner.w, 26.0), 13.0, false, TEXT_3, Align::Center);
    }

    fn item(&mut self, c: &Canvas, item: &Item, r: Rect, number: Option<usize>) {
        let focused = number == Some(self.focus);
        if let Some(number) = number {
            self.hits.push((r, number));
        }
        let danger = matches!(item.action, Action::Target(..) | Action::Agree | Action::Start);
        let tone = if danger { RED } else if self.tone() == GREEN { GREEN } else { BLUE };
        let main = item.look == Look::Main && item.enabled;
        let fill = if main { tone } else if focused { mix(RAISED, tone, 0.14) } else { RAISED };
        if focused {
            c.rect(r.inset(-3.0, -3.0), 15.0, if main { TEXT } else { tone });
            c.rect(r.inset(-1.0, -1.0), 13.0, PANEL);
        }
        c.rect(r, 12.0, if item.enabled { fill } else { mix(PANEL, RAISED, 0.5) });

        let color = if main { CANVAS } else if item.enabled { TEXT } else { mix(PANEL, TEXT_3, 0.7) };
        match item.look {
            Look::Button | Look::Main => c.text(&item.title, r, 16.0, true, color, Align::Center),
            Look::Check(on) => {
                let mark = Rect::new(r.x + r.w - 44.0, r.y + 13.0, 26.0, 26.0);
                c.rect(mark, 7.0, if on { tone } else { TEXT_3 });
                if on {
                    c.tick(mark, CANVAS);
                } else {
                    c.rect(mark.inset(2.0, 2.0), 5.0, fill);
                }
                c.text(&item.title, Rect { w: r.w - 60.0, ..r }, 16.0, true, color, Align::Start);
            }
            Look::Row => {
                let mut text = r.inset(20.0, 9.0);
                if !item.tag.is_empty() {
                    let width = c.width(item.tag, 13.0, true) + 24.0;
                    let tag = Rect::new(r.x + 16.0, r.y + 21.0, width, 28.0);
                    let tone = if item.enabled { BLUE } else { TEXT_3 };
                    c.rect(tag, 14.0, mix(RAISED, tone, 0.18));
                    c.text(item.tag, tag, 13.0, true, tone, Align::Center);
                    text = Rect::new(tag.x + width + 14.0, text.y, r.x + r.w - 20.0 - (tag.x + width + 14.0), text.h);
                }
                c.text(&item.title, Rect { h: 28.0, ..text }, 17.0, true, color, Align::Start);
                let details = if item.enabled { TEXT_2 } else { color };
                c.text(&item.details, Rect { y: text.y + 28.0, h: 24.0, ..text }, 14.0, false, details, Align::Start);
            }
        }
    }

    /// The partitions of a disk in their sizes; what the focused or chosen target erases is red.
    fn disk(&self, c: &Canvas, number: usize, r: Rect) {
        let place = match self.page {
            Page::Confirm { .. } => Some(self.choice().place),
            _ => match self.enabled().get(self.focus) {
                Some(&Action::Target(d, i)) if d == number => Some(self.disks[d].choices[i].place),
                _ => None,
            },
        };
        let parts = &self.disks[number].parts;
        if parts.is_empty() {
            let color = if place.is_some() { RED } else { LINE };
            return c.rect(r, 7.0, color);
        }
        let all: u64 = parts.iter().map(|p| p.1).sum();
        // Small partitions stay visible.
        let room = r.w - (parts.len() - 1) as f32 * 4.0 - parts.len() as f32 * 12.0;
        let mut right = r.x + r.w;
        for (letter, bytes) in parts {
            let width = 12.0 + room * (*bytes as f64 / all.max(1) as f64) as f32;
            let part = Rect { x: right - width, w: width, ..r };
            let erased = match place {
                Some(Place::Disk(_)) => true,
                Some(Place::Partition(l)) => *letter == Some(l),
                None => false,
            };
            c.rect(part, 7.0, if erased { RED } else { LINE });
            if let Some(letter) = letter.filter(|_| width > 40.0) {
                c.text(&letter.to_string(), part, 13.0, true, if erased { CANVAS } else { TEXT_2 }, Align::Center);
            }
            right -= width + 4.0;
        }
    }

    /// Eight groups of six digits, from left to right as they are printed.
    fn recovery_key(&self, c: &Canvas, r: Rect) {
        let Page::Unlock { key, .. } = &self.page else { return };
        let width = (r.w - 7.0 * 8.0) / 8.0;
        for i in 0..8 {
            let group = key.get(i * 6..key.len().min(i * 6 + 6)).unwrap_or_default();
            let place = if english() { 7 - i } else { i };
            let field = Rect::new(r.x + place as f32 * (width + 8.0), r.y + 6.0, width, 56.0);
            let border = if wrong_group(group) { RED } else if key.len() / 6 == i { BLUE } else { LINE };
            c.rect(field, 10.0, border);
            c.rect(field.inset(2.0, 2.0), 8.0, RAISED);
            c.text(group, field, 19.0, true, if wrong_group(group) { RED } else { TEXT }, Align::Center);
        }
    }

    fn progress_bar(&self, c: &Canvas, r: Rect) {
        let nothing = Progress::default();
        let p = if let Page::Running(p) = &self.page { p } else { &nothing };
        let bar = Rect::new(r.x, r.y + 100.0, r.w, 14.0);
        c.rect(bar, 7.0, LINE);
        if let Some(percent) = p.percent {
            c.text(&say!("{}٪", "{}%", own_digits(&percent.to_string())), Rect { h: 84.0, ..r }, 64.0, true, TEXT, Align::Start);
            let width = bar.w * percent as f32 / 100.0;
            if percent > 0 {
                c.rect(Rect { x: bar.x + bar.w - width, w: width, ..bar }, 7.0, BLUE);
            }
        } else {
            // Its length is not known: a piece that runs along the bar.
            let at = self.started.elapsed().as_secs_f32() * 0.5 % 1.0;
            let (from, to) = ((at * 1.3 - 0.3).max(0.0), (at * 1.3).min(1.0));
            c.rect(Rect { x: bar.x + bar.w * (1.0 - to), w: bar.w * (to - from), ..bar }, 7.0, BLUE);
        }
        let below = Rect { y: bar.y + 24.0, h: 28.0, ..r };
        c.text(&p.details, below, 16.0, false, TEXT_2, Align::Start);
        if let (Some(percent @ 2..100), Some(since)) = (p.percent, p.since) {
            let minutes = since.elapsed().as_secs_f32() / percent as f32 * (100 - percent) as f32 / 60.0;
            let text = match minutes.ceil() as u32 {
                0 | 1 => t("کمتر از یک دقیقه مانده", "Less than a minute left").into(),
                m @ 2..90 => say!("حدود {m} دقیقه مانده", "About {m} minutes left"),
                m => say!("حدود {} ساعت مانده", "About {} h left", (m + 30) / 60),
            };
            let half = Rect { w: r.w / 2.0, ..below };
            c.text(&own_digits(&text), half, 16.0, false, TEXT_2, Align::End);
        }
    }
}

/// Every group of a recovery key is a multiple of 11, so a typing error shows at once.
fn wrong_group(key: &str) -> bool {
    key.as_bytes().chunks_exact(6).any(|g| g.iter().fold(0, |n, d| n * 10 + (d - b'0') as u32) % 11 != 0)
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let app = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut App;
    if app.is_null() {
        return unsafe { DefWindowProcW(window, message, w, l) };
    }
    // `run` keeps the App until the window is gone. Nothing below makes Windows call this function again
    // while the App is in use, except closing the window, which only posts the end.
    if message == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    let app = unsafe { &mut *app };
    match message {
        WM_PAINT => {
            app.paint();
            return 0;
        }
        WM_ERASEBKGND => return 1,
        // Alt+F4 would leave nothing but a console, or stop a restore.
        WM_CLOSE if app.winpe || matches!(app.page, Page::Running(_)) => return 0,
        WM_APP => app.receive(),
        WM_TIMER => {
            if !matches!(app.page, Page::Busy(_) | Page::Running(_)) {
                return 0;
            }
        }
        WM_KEYDOWN => app.key(w as VIRTUAL_KEY, l & (1 << 30) != 0),
        WM_CHAR => app.character(w as u32),
        WM_MOUSEMOVE => match app.hit(l) {
            Some(focus) if focus != app.focus => app.focus = focus,
            _ => return 0,
        },
        WM_LBUTTONUP => {
            if let Some(focus) = app.hit(l) {
                app.focus = focus;
                if let Some(action) = app.enabled().get(focus) {
                    app.act(*action);
                }
            }
        }
        WM_MOUSEWHEEL => app.scroll -= (w >> 16 & 0xffff) as i16 as f32 * 0.6,
        WM_SIZE => {}
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    unsafe { InvalidateRect(window, null(), 0) };
    0
}

pub fn run(english: bool) -> Result<()> {
    ENGLISH.store(english, Relaxed);
    load_fonts();
    let winpe = restore::in_winpe();
    unsafe {
        SetProcessDPIAware();
        let (class, title) = (wide("AWBack-rescue"), wide("AWBack"));
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        let (style, x, y, width, height) = if winpe {
            (WS_POPUP, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
        } else {
            (WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1280, 840)
        };
        let window = CreateWindowExW(
            0, class.as_ptr(), title.as_ptr(), style, x, y, width, height, null_mut(), null_mut(), instance, null(),
        );
        if window.is_null() {
            bail!("could not open a window: {}", std::io::Error::last_os_error());
        }
        let app = Box::into_raw(Box::new(App {
            window,
            winpe,
            events: channel(),
            page: Page::Backups,
            found: Found::default(),
            backup: 0,
            disks: vec![],
            target: (0, 0),
            check: Arc::default(),
            focus: 0,
            scroll: 0.0,
            reveal: true,
            hits: vec![],
            scale: 1.0,
            width: 0.0,
            started: Instant::now(),
        }));
        (*app).search();
        SetWindowLongPtrW(window, GWLP_USERDATA, app as isize);
        SetTimer(window, 1, 100, None);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        drop(Box::from_raw(app));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_shown_in_the_calendar_of_the_language() {
        let time = |name| persian_time(name).unwrap();
        assert_eq!(time("2026-12-28 20:05:01"), "دوشنبه ۷ دی ۱۴۰۵، ساعت ۲۰:۰۵");
        assert_eq!(time("2025-03-20 00:00:00"), "پنجشنبه ۳۰ اسفند ۱۴۰۳، ساعت ۰۰:۰۰"); // a leap year
        assert_eq!(time("2025-03-21 00:00:00"), "جمعه ۱ فروردین ۱۴۰۴، ساعت ۰۰:۰۰");
        assert_eq!(time("2024-02-29 10:00:00"), "پنجشنبه ۱۰ اسفند ۱۴۰۲، ساعت ۱۰:۰۰");
        assert_eq!(persian_time("my backup"), None);
        assert_eq!(english_time("2024-02-29 10:00:00").unwrap(), "Thursday, February 29, 2024, 10:00");
    }

    #[test]
    fn progress_lines_are_read() {
        let read = |line| percent(line).unwrap();
        assert_eq!(read("Verifying file data: 12 GiB of 157 GiB (7%) done"), (7, "۱۲ از ۱۵۷ گیگابایت".into()));
        assert_eq!(read("Creating files: 5 of 10 (50%) done"), (50, "۵ از ۱۰ فایل".into()));
        assert!(percent("Done applying WIM image.").is_none());
    }

    #[test]
    fn a_wrong_group_of_a_recovery_key_is_found() {
        assert!(!wrong_group("111111222222333"));
        assert!(wrong_group("111112"));
    }
}
