//! AWBack: full Windows drive backup to a WIM file and quick recovery from WinPE.

pub mod backup;
pub mod browse;
mod canvas;
pub mod cloud;
pub mod disk;
mod hive;
mod media;
mod rescue;
mod restore;
mod vss;
pub mod wim;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

#[derive(Parser)]
#[command(name = "AWBack", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Back up a running drive, or some folders (administrator)
    Backup(BackupArgs),
    /// Run `backup` on a schedule with Task Scheduler (administrator)
    Schedule {
        #[command(flatten)]
        backup: BackupArgs,
        #[command(flatten)]
        when: When,
    },
    /// Remove the schedule of a backup (administrator)
    Unschedule {
        #[arg(long, default_value = "C", value_parser = parse_letter, conflicts_with = "name")]
        source: char,
        #[arg(long)]
        name: Option<String>,
    },
    /// List the backups in an image file
    List { image: PathBuf },
    /// Read a whole image file and check every checksum
    Verify { image: PathBuf },
    /// Copy files or folders out of a backup; existing files are never overwritten
    Extract {
        image: PathBuf,
        /// Backup number from `list`
        #[arg(long)]
        index: u32,
        /// Folder to copy to
        #[arg(long)]
        to: PathBuf,
        /// Paths inside the backup, such as \Users\me\Documents
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// Remove backups from an image file; `compact` then frees their space
    Delete {
        image: PathBuf,
        /// Backup number from `list`; repeatable
        #[arg(long, required = true)]
        index: Vec<u32>,
    },
    /// Move the image file of a backup to another folder or give it another name, with its schedule and log (administrator)
    Move {
        /// The image file as it is now; the options of `backup` and `schedule` say what it will be
        #[arg(long)]
        from: PathBuf,
        #[command(flatten)]
        backup: BackupArgs,
        #[command(flatten)]
        when: When,
    },
    /// DELETE an image file with all its backups, and its schedule (administrator)
    Discard { image: PathBuf },
    /// Rewrite an image file to free the space of removed backups
    Compact { image: PathBuf },
    /// Keep an encrypted second copy of image files in a cloud
    Cloud {
        #[command(subcommand)]
        command: cloud::CloudCmd,
    },
    /// Show disks, partitions and drive letters
    Disks,
    /// Restore a backup; asks for whatever is not given (administrator)
    Restore(restore::RestoreArgs),
    /// Restore a backup in a full window with the arrow keys or the mouse; the recovery disk starts it
    Rescue {
        /// In English instead of Persian
        #[arg(long)]
        english: bool,
    },
    /// ERASE a USB disk and make it a recovery disk (administrator)
    Usb {
        /// Disk number, see `disks`
        #[arg(long)]
        disk: u32,
    },
    /// Make the recovery disk as an ISO file, for a virtual machine or a USB disk with several systems (administrator)
    Iso {
        /// File to write, ending with .iso; an existing one is replaced
        file: PathBuf,
    },
    /// Get the WinPE add-on from Microsoft, for `usb` and `iso` on a computer without the Windows recovery environment
    AddOn,
}

#[derive(Args)]
pub struct BackupArgs {
    /// Folder for the image file, on another disk or a network share
    #[arg(long)]
    to: PathBuf,
    /// Drive to back up
    #[arg(long, default_value = "C", value_parser = parse_letter, conflicts_with = "folder")]
    source: char,
    /// Its letter in the Windows of this computer, if it has another one now; the window of the recovery disk finds it out
    #[arg(long, hide = true, value_parser = parse_letter)]
    letter: Option<char>,
    /// Back up this folder instead of a whole drive; repeat it for more folders
    #[arg(long, requires = "name")]
    folder: Vec<PathBuf>,
    /// Name for the backup; a drive without one goes by its letter
    #[arg(long, value_parser = parse_name)]
    name: Option<String>,
    /// Leave out files and folders: a name such as *.tmp, or a path such as C:\Users\*\Downloads; repeatable
    #[arg(long)]
    exclude: Vec<String>,
    /// Number of backups to keep
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..), conflicts_with = "keep_days")]
    keep: u32,
    /// Keep the backups of the last so many days instead of a number of backups
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    keep_days: Option<u32>,
    /// Never remove the first backup
    #[arg(long)]
    keep_first: bool,
    /// Free the space of removed backups at once; rewrites the image file
    #[arg(long)]
    compact: bool,
    /// Remove the oldest backups while the image file is larger than so many MB; the newest one always stays
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    max_size: Option<u32>,
    /// How hard to compress; counts only when the image file is made
    #[arg(long, value_enum, default_value_t = Compression::Normal)]
    compression: Compression,
    /// Leave the processor to other programs; scheduled runs always do
    #[arg(long)]
    low_priority: bool,
    /// Try again so many times if the backup fails
    #[arg(long, default_value_t = 0)]
    retry: u32,
    /// Minutes between two tries
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..))]
    retry_wait: u32,
    /// Turn the computer off afterwards, unless somebody used it in the last ten minutes
    #[arg(long)]
    shutdown: bool,
    /// Do not check the image file after the backup
    #[arg(long)]
    no_verify: bool,
    /// Show a message in Windows if the backup fails; scheduled runs do
    #[arg(long)]
    notify: bool,
    /// Command to run before the backup, such as a database dump; if it fails, there is no backup
    #[arg(long)]
    before: Option<String>,
    /// Command to run after the backup, also when the backup or the command before it failed
    #[arg(long)]
    after: Option<String>,
    /// Send the image file afterwards to a storage of `cloud connect`: --cloud=s3, sftp or google; can be repeated.
    /// --cloud alone sends to all that are connected
    #[arg(long, value_name = "KIND", num_args = 0..=1, require_equals = true, value_parser = cloud::KINDS)]
    cloud: Option<Vec<String>>,
    /// Do nothing if the backup disk is not connected or today's backup is done; runs of `schedule --on` do
    #[arg(long)]
    if_due: bool,
}

impl BackupArgs {
    /// Names the image file and the task.
    fn id(&self) -> String {
        self.name.clone().unwrap_or(self.own_letter().to_string())
    }

    fn own_letter(&self) -> char {
        self.letter.unwrap_or(self.source)
    }
}

#[derive(Args)]
pub struct When {
    /// Start time, HH:MM; repeat it for more runs a day
    #[arg(long, value_parser = parse_time)]
    time: Vec<String>,
    /// Run on an event instead of at a time, at most once a day; repeatable
    #[arg(long, conflicts_with_all = ["time", "every", "day", "date", "wake"])]
    on: Vec<Event>,
    /// Run again every so many hours after the start time
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=12))]
    every: Option<u32>,
    /// Day of the week, repeatable; every day if omitted
    #[arg(long)]
    day: Vec<Day>,
    /// Day of the month instead of days of the week
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=28), conflicts_with = "day")]
    date: Option<u32>,
    /// Wake the computer from sleep
    #[arg(long)]
    wake: bool,
}

/// At least two characters, to differ from drive letters, and usable as a file name.
fn parse_name(s: &str) -> Result<String, String> {
    let bad = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    if s.chars().count() < 2 || s.contains(bad) || s.trim() != s || s.ends_with('.') {
        return Err(r#"expected a name of 2 or more characters without <>:"/\|?*"#.into());
    }
    Ok(s.into())
}

pub fn parse_letter(s: &str) -> Result<char, String> {
    let mut chars = s.trim_end_matches([':', '\\']).chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Ok(c.to_ascii_uppercase()),
        _ => Err("expected a drive letter such as C".into()),
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
#[value(rename_all = "UPPER")]
pub enum Day {
    Sun,
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum Compression {
    None,
    Fast,
    Normal,
    High,
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Event {
    /// A disk was connected
    Connect,
    /// You signed in
    Logon,
    /// The computer was locked
    Lock,
}

fn parse_time(s: &str) -> Result<String, String> {
    let number = |s: &str, max: u32| s.len() == 2 && s.parse().is_ok_and(|n: u32| n <= max);
    match s.split_once(':') {
        Some((h, m)) if number(h, 23) && number(m, 59) => Ok(s.into()),
        _ => Err("expected a time such as 20:00".into()),
    }
}

/// Drive letter a path is on; None for network paths.
pub fn drive_of(path: &Path) -> Result<Option<char>> {
    Ok(match std::path::absolute(path)?.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(c) | Prefix::VerbatimDisk(c) => Some((c as char).to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    })
}

/// Drive letter of the running Windows (X in WinPE).
pub fn system_letter() -> Result<char> {
    let drive = std::env::var("SystemDrive")?;
    parse_letter(&drive).map_err(anyhow::Error::msg)
}

/// Runs a Windows tool quietly; its output is shown only when it fails.
pub fn tool<S: AsRef<OsStr>>(program: &str, args: &[S]) -> Result<()> {
    quietly(Command::new(program).args(args))
}

fn quietly(command: &mut Command) -> Result<()> {
    let program = command.get_program().display().to_string();
    let out = command.output().with_context(|| format!("could not start {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} {} failed ({}):\n{}{}",
            command.get_args().next().unwrap_or_default().display(),
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

pub fn ask(question: &str) -> Result<String> {
    print!("{question} ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        bail!("no answer");
    }
    Ok(line.trim().to_string())
}

/// Last gate before anything is erased: the user has to type the exact words.
pub fn confirm_erase(words: &str) -> Result<()> {
    if ask(&format!("Type {words} to continue:"))? != words {
        bail!("cancelled, nothing was changed");
    }
    Ok(())
}

fn need_admin() -> Result<()> {
    if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } == 0 {
        bail!("run this command as administrator");
    }
    Ok(())
}

fn print_disks() {
    let volumes = disk::volumes();
    for d in disk::disks() {
        println!("{}{}", d.describe(), if d.gpt { "" } else { " - not GPT" });
        for p in &d.parts {
            let volume = volumes.iter().find(|v| v.place == Some((d.number, p.number)));
            let kind = if p.efi { "EFI system partition" } else { "no drive letter" };
            let text = volume.map_or(kind.to_string(), |v| v.describe());
            println!("    partition {}: {} {}", p.number, disk::gb(p.size), text);
        }
    }
}

fn list(image: &Path) -> Result<()> {
    for i in wim::images(image)? {
        println!("{:>3}  {}  {}  {}", i.index, i.name, disk::gb(i.bytes), i.description);
    }
    Ok(())
}

pub fn run() -> Result<()> {
    let command = Cli::parse().command;
    if matches!(command, Cmd::Backup(_) | Cmd::Schedule { .. } | Cmd::Unschedule { .. } | Cmd::Move { .. } | Cmd::Discard { .. } | Cmd::Restore(_) | Cmd::Usb { .. } | Cmd::Iso { .. }) {
        need_admin()?;
    }
    // Backups take hours; the computer must not go to sleep meanwhile. Ends with the program.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
    match command {
        Cmd::Backup(args) => backup::backup(&args),
        Cmd::Schedule { backup, when } => backup::schedule(&backup, &when),
        Cmd::Unschedule { source, name } => backup::unschedule(&name.unwrap_or(source.to_string())),
        Cmd::List { image } => list(&image),
        Cmd::Verify { image } => wim::verify(&image),
        Cmd::Extract { image, index, to, paths } => wim::extract(&image, index, &to, &paths),
        Cmd::Delete { image, mut index } => {
            // From the last one, because the numbers after a removed backup change.
            index.sort();
            index.dedup();
            index.iter().rev().try_for_each(|&index| wim::delete(&image, index))
        }
        Cmd::Move { from, backup, when } => backup::move_image(&from, &backup, &when),
        Cmd::Discard { image } => backup::discard(&image),
        Cmd::Compact { image } => wim::compact(&image),
        Cmd::Cloud { command } => cloud::run(&command),
        Cmd::Disks => {
            print_disks();
            Ok(())
        }
        Cmd::Restore(args) => restore::restore(args),
        Cmd::Rescue { english } => rescue::run(english),
        Cmd::Usb { disk } => media::make_usb(disk),
        Cmd::Iso { file } => media::make_iso(&file),
        Cmd::AddOn => media::install_add_on(),
    }
}
