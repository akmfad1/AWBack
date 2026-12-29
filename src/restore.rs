use crate::backup::FOLDERS;
use crate::disk::{self, Disk, Volume, diskpart, gb};
use crate::hive::{Hive, utf16};
use crate::{ask, confirm_erase, drive_of, parse_letter, system_letter, tool, wim};
use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

const SYSTEM_HIVE: &str = r"Windows\System32\config\SYSTEM";

#[derive(Args)]
pub struct RestoreArgs {
    /// Image file; if omitted, drives are searched and you choose
    #[arg(long)]
    image: Option<PathBuf>,
    /// Backup number from `list`
    #[arg(long)]
    index: Option<u32>,
    /// ERASE only this partition and restore into it; other partitions stay
    #[arg(long, value_parser = parse_letter, conflicts_with = "disk")]
    partition: Option<char>,
    /// ERASE this whole disk, partition it again and restore to it
    #[arg(long)]
    disk: Option<u32>,
    /// Do not check the image file before erasing the target
    #[arg(long)]
    no_verify: bool,
}

pub enum Target {
    Partition(Volume, Disk),
    WholeDisk(Disk),
}

/// Why a target cannot be used. The window of the recovery disk says it in Persian.
#[derive(Debug)]
pub enum Refusal {
    RunningWindows,
    HasImage,
    NotBasic(char),
    NoEfi,
    TooSmall { needs: u64, has: u64 },
}

impl std::error::Error for Refusal {}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Refusal::RunningWindows => {
                f.write_str("this would erase the running Windows; start the computer from the recovery USB disk instead")
            }
            Refusal::HasImage => f.write_str("the image file is on the target that would be erased"),
            Refusal::NotBasic(letter) => write!(f, "{letter}: is not a normal data partition on a GPT disk"),
            Refusal::NoEfi => f.write_str("this disk has no EFI system partition; restore to the whole disk"),
            Refusal::TooSmall { needs, has } => {
                write!(f, "the backup needs {} but the target has only {}", gb(*needs), gb(*has))
            }
        }
    }
}

pub fn restore(args: RestoreArgs) -> Result<()> {
    let path = match args.image {
        Some(path) => path,
        None => choose_image()?,
    };
    let images = wim::images(&path)?;
    let newest = images.last().context("the image file has no backups")?.index;
    let index = match args.index {
        Some(index) => index,
        None => {
            for i in &images {
                println!("{:>3}  {}  {}  {}", i.index, i.name, gb(i.bytes), i.description);
            }
            match ask(&format!("Backup number [{newest}]:"))?.as_str() {
                "" => newest,
                text => text.parse()?,
            }
        }
    };
    let image = images.iter().find(|i| i.index == index).context("there is no backup with that number")?;
    if image.description.starts_with(FOLDERS) {
        bail!("this is a backup of folders, not of a drive; copy its files with `extract`");
    }
    let is_windows = has_windows(&path, index)?;

    let target = match (args.partition, args.disk) {
        (Some(letter), _) => partition_target(letter)?,
        (_, Some(number)) => Target::WholeDisk(disk::find_disk(number)?),
        _ => choose_target()?,
    };
    let esp = check_target(&target, &path, image.bytes, is_windows)?;

    if !args.no_verify {
        println!("Checking the image file before anything is erased...");
        wim::verify(&path)?;
    }

    println!("\nRestore: {} ({})", image.name, image.description);
    let (letter, esp_letter, esp_is_temporary) = match &target {
        Target::Partition(volume, d) => {
            println!("Onto:    {}\n         on {}", volume.describe(), d.describe());
            println!("ALL FILES ON {}: WILL BE ERASED.", volume.letter);
            confirm_erase(&format!("ERASE {}", volume.letter))?;
            prepare_partition(volume, d, esp)?
        }
        Target::WholeDisk(d) => {
            println!("Onto:    {}", d.describe());
            for v in disk::volumes().iter().filter(|v| v.place.is_some_and(|p| p.0 == d.number)) {
                println!("         {}", v.describe());
            }
            println!("ALL PARTITIONS ON DISK {} WILL BE ERASED.", d.number);
            confirm_erase(&format!("ERASE DISK {}", d.number))?;
            prepare_disk(d)?
        }
    };

    let root = format!(r"{letter}:\");
    wim::run(&[
        OsStr::new("apply"), path.as_os_str(), index.to_string().as_ref(), root.as_ref(), "--norpfix".as_ref(),
    ])?;
    if is_windows {
        let esp_letter = esp_letter.context("no EFI system partition")?;
        // Both are tried even if one fails.
        let (boot, letter_c) = (make_bootable(letter, esp_letter), keep_letter_c(letter));
        if esp_is_temporary {
            let _ = diskpart(&format!("select volume {esp_letter}\nremove letter={esp_letter}\n"));
        }
        boot.and(letter_c).context("files were restored, but Windows may not start")?;
    }
    println!("Restore finished.");
    Ok(())
}

pub fn has_windows(image: &Path, index: u32) -> Result<bool> {
    wim::contains(image, index, &SYSTEM_HIVE.replace('\\', "/"))
}

/// Lets the user open drives that are locked by BitLocker, since the backup may be on one.
fn unlock_drives() -> Result<()> {
    for v in disk::volumes() {
        while disk::is_locked(v.letter) {
            println!("Drive {}: is locked by BitLocker.", v.letter);
            let answer = ask("Its 48-digit recovery key, P to type its password, or Enter to skip it:")?;
            let drive = format!("{}:", v.letter);
            let result = match answer.as_str() {
                "" => break,
                // manage-bde asks for the password itself and does not show it.
                "p" | "P" => Command::new("manage-bde").args(["-unlock", &drive, "-Password"]).status().map(drop).map_err(Into::into),
                key => tool("manage-bde", &["-unlock", &drive, "-RecoveryPassword", key]),
            };
            if let Err(e) = result {
                println!("{e:#}");
            }
        }
    }
    Ok(())
}

/// Looks for AWBack files in the root and first-level folders of every drive.
pub fn find_images() -> Vec<PathBuf> {
    let mut found = vec![];
    for v in disk::volumes().iter().filter(|v| !v.fs.is_empty()) {
        let root = PathBuf::from(format!(r"{}:\", v.letter));
        let folders = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
        for folder in std::iter::once(root.clone()).chain(folders) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let ours = stem.len() > 2 && stem.as_bytes()[stem.len() - 2] == b'-';
                if ours && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wim")) {
                    found.push(path);
                }
            }
        }
    }
    found
}

fn choose_image() -> Result<PathBuf> {
    unlock_drives()?;
    let found = find_images();
    for (i, path) in found.iter().enumerate() {
        println!("{:>3}  {}", i + 1, path.display());
    }
    let answer = ask("Image file (number from the list, or a full path):")?;
    match answer.parse::<usize>() {
        Ok(n) => found.into_iter().nth(n.wrapping_sub(1)).context("there is no image with that number"),
        Err(_) => Ok(answer.into()),
    }
}

fn choose_target() -> Result<Target> {
    crate::print_disks();
    println!("Enter a drive letter to erase only that partition (other partitions stay),");
    println!("or a disk number to erase that whole disk (new or replaced disk).");
    let answer = ask("Target:")?;
    match answer.parse() {
        Ok(number) => Ok(Target::WholeDisk(disk::find_disk(number)?)),
        Err(_) => partition_target(parse_letter(&answer).map_err(|e| anyhow!(e))?),
    }
}

pub fn partition_target(letter: char) -> Result<Target> {
    let volume = disk::find_volume(letter)?;
    let (number, _) = volume.place.with_context(|| format!("{letter}: is not a disk partition"))?;
    Ok(Target::Partition(volume, disk::find_disk(number)?))
}

/// Refuses unsafe or impossible targets while nothing has been changed yet.
/// Returns the partition number of the existing EFI system partition, if one is needed.
pub fn check_target(target: &Target, image: &Path, bytes: u64, is_windows: bool) -> Result<Option<u32>> {
    let same_target = |letter: char| -> Result<bool> {
        Ok(match target {
            Target::Partition(v, _) => v.letter == letter,
            Target::WholeDisk(d) => disk::find_volume(letter)?.place.is_some_and(|p| p.0 == d.number),
        })
    };
    if same_target(system_letter()?)? {
        bail!(Refusal::RunningWindows);
    }
    if let Some(letter) = drive_of(image)?
        && same_target(letter)?
    {
        bail!(Refusal::HasImage);
    }

    let mut esp = None;
    let size = match target {
        Target::Partition(volume, d) => {
            let number = volume.place.context("no partition")?.1;
            let part = d.parts.iter().find(|p| p.number == number).context("the partition was not found")?;
            if !d.gpt || !part.basic {
                bail!(Refusal::NotBasic(volume.letter));
            }
            if is_windows {
                let part = d.parts.iter().find(|p| p.efi);
                esp = Some(part.ok_or(Refusal::NoEfi)?.number);
            }
            part.size
        }
        Target::WholeDisk(d) => d.size,
    };
    if bytes > size {
        bail!(Refusal::TooSmall { needs: bytes, has: size });
    }
    Ok(esp)
}

type Prepared = (char, Option<char>, bool);

fn prepare_partition(volume: &Volume, d: &Disk, esp: Option<u32>) -> Result<Prepared> {
    let label = if volume.label.is_empty() { "Windows" } else { &volume.label };
    diskpart(&format!(
        "select volume {}\nformat quick fs=ntfs label=\"{label}\" override\n",
        volume.letter
    ))?;
    let Some(esp) = esp else { return Ok((volume.letter, None, false)) };
    let place = Some((d.number, esp));
    if let Some(v) = disk::volumes().iter().find(|v| v.place == place) {
        return Ok((volume.letter, Some(v.letter), false));
    }
    let letter = disk::free_letter(&[])?;
    diskpart(&format!("select disk {}\nselect partition {esp}\nassign letter={letter}\n", d.number))?;
    Ok((volume.letter, Some(letter), true))
}

fn prepare_disk(d: &Disk) -> Result<Prepared> {
    let windows = disk::free_letter(&[])?;
    let esp = disk::free_letter(&[windows])?;
    diskpart(&format!(
        "select disk {}\n\
         online disk noerr\n\
         attributes disk clear readonly noerr\n\
         clean\n\
         convert gpt\n\
         create partition efi size=260\n\
         format quick fs=fat32 label=\"System\"\n\
         assign letter={esp}\n\
         create partition msr size=16\n\
         create partition primary\n\
         format quick fs=ntfs label=\"Windows\"\n\
         assign letter={windows}\n",
        d.number
    ))?;
    Ok((windows, Some(esp), true))
}

/// Windows finds C: by partition id. On a new partition the old id is gone, and Windows could start
/// with another letter, so the new id is written into the restored registry.
fn keep_letter_c(letter: char) -> Result<()> {
    let data: String = mounted_id(letter)?.iter().map(|b| format!("{b:02X}")).collect();

    let hive = r"HKLM\AWBack-restore";
    tool("reg", &["load", hive, &format!(r"{letter}:\{SYSTEM_HIVE}")])?;
    let key = format!(r"{hive}\MountedDevices");
    let result = tool("reg", &["add", &key, "/v", r"\DosDevices\C:", "/t", "REG_BINARY", "/d", &data, "/f"]);
    tool("reg", &["unload", hive])?;
    result
}

/// What Windows writes in MountedDevices for the letter of this partition.
fn mounted_id(letter: char) -> Result<Vec<u8>> {
    let (number, part) = disk::find_volume(letter)?.place.with_context(|| format!("{letter}: is not a disk partition"))?;
    let d = disk::find_disk(number)?;
    let part = d.parts.iter().find(|p| p.number == part).context("the partition was not found")?;
    Ok([b"DMIO:ID:", &part.id[..]].concat())
}

/// Name of the computer and letter of a drive as its Windows knows them. WinPE has a name of its own and may use
/// other letters, but its backups belong in the same file as those made in Windows.
pub fn names_in_windows(letter: char) -> (String, char) {
    if !in_winpe() {
        return (std::env::var("COMPUTERNAME").unwrap_or_default(), letter);
    }
    let id = mounted_id(letter).unwrap_or_default();
    let mut drives: Vec<_> = disk::volumes().iter().map(|v| v.letter).filter(|&l| system_letter().ok() != Some(l)).collect();
    // The Windows on the drive itself comes first.
    drives.sort_by_key(|&l| l != letter);
    let mut computer = None;
    for windows in drives {
        match read_names(windows, &id) {
            Ok((name, Some(own))) => return (name, own),
            Ok((name, None)) => drop(computer.get_or_insert(name)),
            Err(_) => {}
        }
    }
    (computer.unwrap_or("PC".into()), letter)
}

fn read_names(windows: char, id: &[u8]) -> Result<(String, Option<char>)> {
    let hive = Hive::open(Path::new(&format!(r"{windows}:\{SYSTEM_HIVE}")))?;
    let names = || {
        let set = hive.value("Select", "Current")?.first()?;
        let name = hive.value(&format!(r"ControlSet{set:03}\Control\ComputerName\ComputerName"), "ComputerName")?;
        let own = ('A'..='Z').find(|l| hive.value("MountedDevices", &format!(r"\DosDevices\{l}:")) == Some(id));
        Some((utf16(name), own))
    };
    names().context("the registry has no name of the computer")
}

fn make_bootable(letter: char, esp: char) -> Result<()> {
    let (windows, esp) = (format!(r"{letter}:\Windows"), format!("{esp}:"));
    let mut args = vec![windows.as_str(), "/s", &esp, "/f", "UEFI"];
    // In WinPE the restored Windows becomes this computer's boot entry. In a full Windows the target
    // is a second disk, and this computer's own boot order must stay as it is.
    if !in_winpe() {
        args.push("/nofirmwaresync");
    }
    tool("bcdboot", &args).or_else(|error| {
        // A computer whose Secure Boot has the certificate of 2023 takes the boot files signed with it, which an
        // older Windows does not have; this takes those it has. The bcdboot of an older WinPE does not know it.
        args.push("/offline");
        tool("bcdboot", &args).map_err(|_| error)
    })
}

pub fn in_winpe() -> bool {
    tool("reg", &["query", r"HKLM\SYSTEM\CurrentControlSet\Control\MiniNT"]).is_ok()
}
