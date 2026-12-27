//! wimback: full Windows drive backup to a WIM file and quick recovery from WinPE.

mod backup;
mod disk;
mod media;
mod restore;
mod wim;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;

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
        #[arg(long)]
        time: String,
        /// Day of the week (SUN, MON, ...); every day if omitted
        #[arg(long)]
        day: Option<String>,
    },
    /// List the backups in an image file
    List { image: PathBuf },
    /// Read a whole image file and check every checksum
    Verify { image: PathBuf },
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

fn run() -> Result<()> {
    let command = Cli::parse().command;
    if matches!(command, Cmd::Backup(_) | Cmd::Schedule { .. } | Cmd::Restore(_) | Cmd::Usb { .. }) {
        need_admin()?;
    }
    match command {
        Cmd::Backup(args) => backup::backup(&args),
        Cmd::Schedule { backup, time, day } => backup::schedule(&backup, &time, day.as_deref()),
        Cmd::List { image } => list(&image),
        Cmd::Verify { image } => wim::run(&[OsStr::new("verify"), image.as_os_str()]),
        Cmd::Compact { image } => wim::run(&[OsStr::new("optimize"), image.as_os_str()]),
        Cmd::Disks => {
            print_disks();
            Ok(())
        }
        Cmd::Restore(args) => restore::restore(args),
        Cmd::Usb { disk } => media::make_usb(disk),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("ERROR: {e:#}");
        std::process::exit(1);
    }
}
