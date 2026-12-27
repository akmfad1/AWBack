use crate::{BackupArgs, Day, disk, drive_of, tool, wim};
use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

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

/// The image file that holds the backups of a drive of this computer.
pub fn image_path(to: &Path, source: char) -> Result<PathBuf> {
    Ok(to.join(format!("{}-{source}.wim", std::env::var("COMPUTERNAME")?)))
}

fn create(args: &BackupArgs) -> Result<()> {
    let computer = std::env::var("COMPUTERNAME")?;
    let image = image_path(&args.to, args.source)?;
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
        wim::delete(&image, 1)?;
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

fn task_name(source: char) -> String {
    format!("wimback {source}")
}

/// The task is made from XML because the plain `schtasks` options cannot ask for a missed run to be
/// made up later, stop on battery power and limit the command line to 261 characters.
pub fn schedule(args: &BackupArgs, time: &str, day: Option<Day>) -> Result<()> {
    check_destination(args)?;
    let xml = task_xml(args, time, day)?;
    let file = std::env::temp_dir().join(format!("wimback-{}.xml", std::process::id()));
    std::fs::write(&file, xml.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>())?;
    let task = task_name(args.source);
    let result = tool("schtasks", &["/Create", "/F", "/TN", &task, "/XML", &file.to_string_lossy()]);
    let _ = std::fs::remove_file(&file);
    result.context("the task was not created")?;
    println!("Task \"{task}\" was created; it runs while you are signed in.");
    Ok(())
}

fn task_xml(args: &BackupArgs, time: &str, day: Option<Day>) -> Result<String> {
    let escape = |s: String| s.replace('&', "&amp;").replace('<', "&lt;");
    let exe = escape(std::env::current_exe()?.display().to_string());
    let to = std::path::absolute(&args.to)?.display().to_string();
    let to = escape(to.trim_end_matches('\\').into());
    let verify = if args.no_verify { " --no-verify" } else { "" };
    let when = match day {
        None => "<ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>".to_string(),
        Some(day) => {
            let name = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][day as usize];
            format!(
                "<ScheduleByWeek><DaysOfWeek><{name} /></DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>"
            )
        }
    };
    Ok(format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?>
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">
  <Triggers><CalendarTrigger><StartBoundary>{today}T{time}:00</StartBoundary>{when}</CalendarTrigger></Triggers>
  <Principals><Principal id=\"Author\">
    <LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel>
  </Principal></Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context=\"Author\"><Exec>
    <Command>{exe}</Command>
    <Arguments>backup --source {source} --keep {keep} --to \"{to}\"{verify}</Arguments>
  </Exec></Actions>
</Task>",
        today = &now()[..10],
        source = args.source,
        keep = args.keep,
    ))
}

pub fn unschedule(source: char) -> Result<()> {
    tool("schtasks", &["/Delete", "/F", "/TN", &task_name(source)])
}

/// Time, and the English day name unless it is daily, of the task for a drive.
pub fn scheduled(source: char) -> Result<Option<(String, Option<String>)>> {
    let out = Command::new("schtasks")
        .args(["/Query", "/XML", "/TN", &task_name(source)])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(parse_task(&String::from_utf8_lossy(&out.stdout)))
}

fn parse_task(xml: &str) -> Option<(String, Option<String>)> {
    let after = |tag: &str| xml.split_once(tag).map(|(_, rest)| rest);
    let time = after("<StartBoundary>")?.split_once('T')?.1.get(..5)?.to_string();
    let day = after("<DaysOfWeek>").and_then(|rest| {
        let day = rest.split_once('<')?.1;
        Some(day.split_once([' ', '/'])?.0.to_string())
    });
    Some((time, day))
}

fn now() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_time_and_day_are_read_back() {
        let args = BackupArgs { to: r"E:\A & B\".into(), source: 'C', keep: 3, no_verify: false };
        let weekly = task_xml(&args, "20:15", Some(Day::Fri)).unwrap();
        assert_eq!(parse_task(&weekly), Some(("20:15".into(), Some("Friday".into()))));
        assert!(weekly.contains(r#"--to "E:\A &amp; B"<"#));
        assert_eq!(parse_task(&task_xml(&args, "03:00", None).unwrap()), Some(("03:00".into(), None)));
    }
}
