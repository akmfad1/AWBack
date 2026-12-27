//! wimback: full Windows drive backup to a WIM file and quick recovery from WinPE.

pub mod backup;
pub mod browse;
pub mod disk;
mod media;
mod restore;
pub mod wim;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Back up a running drive (administrator)
    Backup(BackupArgs),
    /// Run `backup` on a schedule with Task Scheduler (administrator)
    Schedule {
        #[command(flatten)]
        backup: BackupArgs,
        /// Start time, HH:MM
        #[arg(long, value_parser = parse_time)]
        time: String,
        /// Day of the week; every day if omitted
        #[arg(long)]
        day: Option<Day>,
    },
    /// Remove the schedule of a drive (administrator)
    Unschedule {
        #[arg(long, default_value = "C", value_parser = parse_letter)]
        source: char,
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
    /// Remove one backup from an image file; `compact` then frees its space
    Delete {
        image: PathBuf,
        /// Backup number from `list`
        #[arg(long)]
        index: u32,
    },
    /// Rewrite an image file to free the space of removed backups
    Compact { image: PathBuf },
    /// Show disks, partitions and drive letters
    Disks,
    /// Restore a backup; asks for whatever is not given (administrator)
    Restore(restore::RestoreArgs),
    /// ERASE a USB disk and make it a recovery disk (administrator, needs the ADK WinPE add-on)
    Usb {
        /// Disk number, see `disks`
        #[arg(long)]
        disk: u32,
    },
}

#[derive(Args)]
pub struct BackupArgs {
    /// Folder for the image file, on another disk or a network share
    #[arg(long)]
    to: PathBuf,
    /// Drive to back up
    #[arg(long, default_value = "C", value_parser = parse_letter)]
    source: char,
    /// Number of backups to keep
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..))]
    keep: u32,
    /// Do not check the image file after the backup
    #[arg(long)]
    no_verify: bool,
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
    let out = Command::new(program).args(args).output().with_context(|| format!("could not start {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} {} failed ({}):\n{}{}",
            args[0].as_ref().display(),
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
    if matches!(command, Cmd::Backup(_) | Cmd::Schedule { .. } | Cmd::Unschedule { .. } | Cmd::Restore(_) | Cmd::Usb { .. }) {
        need_admin()?;
    }
    // Backups take hours; the computer must not go to sleep meanwhile. Ends with the program.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
    match command {
        Cmd::Backup(args) => backup::backup(&args),
        Cmd::Schedule { backup, time, day } => backup::schedule(&backup, &time, day),
        Cmd::Unschedule { source } => backup::unschedule(source),
        Cmd::List { image } => list(&image),
        Cmd::Verify { image } => wim::run(&[OsStr::new("verify"), image.as_os_str()]),
        Cmd::Extract { image, index, to, paths } => wim::extract(&image, index, &to, &paths),
        Cmd::Delete { image, index } => wim::delete(&image, index),
        Cmd::Compact { image } => wim::run(&[OsStr::new("optimize"), image.as_os_str()]),
        Cmd::Disks => {
            print_disks();
            Ok(())
        }
        Cmd::Restore(args) => restore::restore(args),
        Cmd::Usb { disk } => media::make_usb(disk),
    }
}
