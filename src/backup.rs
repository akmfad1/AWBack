use crate::{BackupArgs, disk, drive_of, tool, wim};
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// Fast LZX: close to the size of the default level in much less time.
const COMPRESS: &str = "--compress=LZX:20";

pub fn backup(args: &BackupArgs) -> Result<()> {
    check_destination(args)?;
    std::fs::create_dir_all(&args.to)?;
    let result = create(args);
    let line = match &result {
        Ok(()) => "OK".to_string(),
        Err(e) => format!("FAILED: {e:#}"),
    };
    // Scheduled runs have no window to read, so the outcome is also kept next to the image.
    let mut log = std::fs::File::options().create(true).append(true).open(args.to.join("wimback.log"))?;
    writeln!(log, "{} {}: {line}", now(), args.source)?;
    result
}

fn create(args: &BackupArgs) -> Result<()> {
    let computer = std::env::var("COMPUTERNAME")?;
    let image = args.to.join(format!("{computer}-{}.wim", args.source));
    let source = format!(r"{}:\", args.source);
    let name = now();
    let description = format!("{}: of {computer}", args.source);

    // --norpfix keeps link targets as they are. Otherwise links to C: would point to whatever letter
    // the drive has in WinPE while restoring.
    if image.exists() {
        // Data that is already in the file is stored only once. --update-of would be faster, but it
        // trusts timestamps, which Windows does not update for files held open (databases).
        wim::run(&[
            OsStr::new("append"), source.as_ref(), image.as_os_str(), name.as_ref(), description.as_ref(),
            "--snapshot".as_ref(), "--norpfix".as_ref(),
        ])?;
        check(args, &image)?;
    } else {
        let partial = image.with_extension("wim.partial");
        wim::run(&[
            OsStr::new("capture"), source.as_ref(), partial.as_os_str(), name.as_ref(), description.as_ref(),
            "--snapshot".as_ref(), "--norpfix".as_ref(), COMPRESS.as_ref(),
        ])?;
        check(args, &partial)?;
        std::fs::rename(&partial, &image)?;
    }

    // Old backups go only after the new one is known to be good.
    for _ in args.keep as usize..wim::images(&image)?.len() {
        wim::run(&[OsStr::new("delete"), image.as_os_str(), "1".as_ref(), "--soft".as_ref()])?;
    }
    println!("Backup {name} is in {}", image.display());
    Ok(())
}

fn check(args: &BackupArgs, image: &Path) -> Result<()> {
    if args.no_verify {
        return Ok(());
    }
    wim::run(&[OsStr::new("verify"), image.as_os_str()])
}

fn check_destination(args: &BackupArgs) -> Result<()> {
    let source = disk::find_volume(args.source)?;
    if source.fs != "NTFS" {
        bail!("{}: is not an NTFS drive", args.source);
    }
    let Some(letter) = drive_of(&args.to)? else { return Ok(()) };
    if letter == args.source {
        bail!("the backup cannot be stored on the drive being backed up");
    }
    let target = disk::find_volume(letter)?;
    if target.fs == "FAT32" {
        bail!("{letter}: is FAT32, which cannot hold files over 4 GB; use NTFS or exFAT");
    }
    if let (Some(a), Some(b)) = (source.place, target.place)
        && a.0 == b.0
    {
        println!("WARNING: {letter}: is on the same physical disk; if that disk fails, the backup is lost too.");
    }
    Ok(())
}

pub fn schedule(args: &BackupArgs, time: &str, day: Option<&str>) -> Result<()> {
    check_destination(args)?;
    let exe = std::env::current_exe()?;
    let to = std::path::absolute(&args.to)?;
    let mut run = format!(
        "\"{}\" backup --source {} --keep {} --to \"{}\"",
        exe.display(), args.source, args.keep, to.display().to_string().trim_end_matches('\\')
    );
    if args.no_verify {
        run.push_str(" --no-verify");
    }
    let task = format!("wimback {}", args.source);
    let mut cmd = vec!["/Create", "/F", "/RL", "HIGHEST", "/TN", &task, "/ST", time, "/TR", &run];
    match day {
        Some(day) => cmd.extend(["/SC", "WEEKLY", "/D", day]),
        None => cmd.extend(["/SC", "DAILY"]),
    }
    tool("schtasks", &cmd).context("the task was not created")?;
    println!("Task \"{task}\" was created; it runs while you are signed in.");
    Ok(())
}

fn now() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
