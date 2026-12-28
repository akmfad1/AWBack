use crate::{confirm_erase, disk, drive_of, system_letter, tool, wim};
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const STARTNET: &str = "wpeinit\r\n@echo off\r\npath %path%;X:\\wimback\r\nwimback restore\r\n\
    echo.\r\necho Run \"wimback restore\" to try again, or \"wpeutil reboot\" to restart.\r\n";

pub fn make_usb(number: u32) -> Result<()> {
    let program_files = std::env::var("ProgramFiles(x86)")?;
    let winpe = PathBuf::from(program_files).join(
        r"Windows Kits\10\Assessment and Deployment Kit\Windows Preinstallation Environment\amd64",
    );
    if !winpe.join(r"en-us\winpe.wim").exists() {
        bail!("install the \"Windows PE add-on for the Windows ADK\" first; not found: {}", winpe.display());
    }

    let d = disk::find_disk(number)?;
    if !d.is_usb_or_vhd() {
        bail!("disk {number} ({}) is not a USB disk", d.model);
    }
    let on_disk: Vec<_> = disk::volumes().into_iter().filter(|v| v.place.is_some_and(|p| p.0 == number)).collect();
    let exe_drive = drive_of(&std::env::current_exe()?)?;
    if on_disk.iter().any(|v| Some(v.letter) == exe_drive || system_letter().ok() == Some(v.letter)) {
        bail!("disk {number} is in use by Windows or by this program");
    }
    println!("{}", d.describe());
    for v in &on_disk {
        println!("    {}", v.describe());
    }
    println!("EVERYTHING ON THIS DISK WILL BE ERASED.");
    confirm_erase(&format!("ERASE DISK {number}"))?;

    let letter = disk::free_letter(&[])?;
    // Windows formats FAT32 only up to 32 GB, and UEFI needs FAT32.
    let size = if d.size > 32 << 30 { " size=32000" } else { "" };
    disk::diskpart(&format!(
        "select disk {number}\n\
         clean\n\
         convert mbr noerr\n\
         create partition primary{size}\n\
         format quick fs=fat32 label=\"WIMBACK\"\n\
         active\n\
         assign letter={letter}\n"
    ))?;
    write_media(&winpe, Path::new(&format!(r"{letter}:\")))?;
    println!("Recovery disk {letter}: is ready. Start the computer from it once to be sure that it works.");
    Ok(())
}

fn write_media(winpe: &Path, root: &Path) -> Result<()> {
    println!("Copying WinPE...");
    let status = Command::new("robocopy")
        .arg(winpe.join("Media"))
        .arg(root)
        .args(["/E", "/NJH", "/NJS", "/NFL", "/NDL", "/NP"])
        .status()?;
    if status.code().is_none_or(|c| c >= 8) {
        bail!("robocopy failed ({status})");
    }
    // Made on this computer's disk, because USB disks are slow.
    let work = std::env::temp_dir().join(format!("wimback-usb-{}", std::process::id()));
    fs::create_dir_all(work.join("mount"))?;
    let result = make_boot_image(winpe, &work).and_then(|boot| {
        println!("Copying the boot image...");
        fs::create_dir_all(root.join("sources"))?;
        fs::copy(boot, root.join(r"sources\boot.wim"))?;
        Ok(())
    });
    let _ = fs::remove_dir_all(&work);
    result
}

fn make_boot_image(winpe: &Path, work: &Path) -> Result<PathBuf> {
    let (boot, startnet) = (work.join("boot.wim"), work.join("startnet.cmd"));
    fs::copy(winpe.join(r"en-us\winpe.wim"), &boot)?;
    add_bitlocker(winpe, &boot, &work.join("mount"))?;
    fs::write(&startnet, STARTNET)?;
    add_program(&boot, &startnet)?;
    Ok(boot)
}

/// Without these packages WinPE cannot open a backup disk that is encrypted with BitLocker.
fn add_bitlocker(winpe: &Path, boot: &Path, mount: &Path) -> Result<()> {
    println!("Adding BitLocker to WinPE, which takes a few minutes...");
    let (boot, mount) = (boot.display(), mount.display());
    let mount_dir = format!("/MountDir:{mount}");
    tool("dism", &["/Mount-Image", &format!("/ImageFile:{boot}"), "/Index:1", &mount_dir])?;
    let packages = ["WinPE-WMI.cab", r"en-us\WinPE-WMI_en-us.cab", "WinPE-SecureStartup.cab", r"en-us\WinPE-SecureStartup_en-us.cab"];
    let result = packages.iter().try_for_each(|package| {
        let path = winpe.join("WinPE_OCs").join(package);
        tool("dism", &[&*format!("/Image:{mount}"), "/Add-Package", &format!("/PackagePath:{}", path.display())])
    });
    let result = result.and_then(|_| tool("dism", &["/Unmount-Image", &mount_dir, "/Commit"]));
    if result.is_err() {
        let _ = tool("dism", &["/Unmount-Image", &mount_dir, "/Discard"]);
    }
    result.context("could not add BitLocker to WinPE")
}

fn add_program(boot: &Path, startnet: &Path) -> Result<()> {
    let wimlib = wim::dir()?;
    let files = [
        (std::env::current_exe()?, "/wimback/wimback.exe"),
        (wimlib.join("wimlib-imagex.exe"), "/wimback/wimlib/wimlib-imagex.exe"),
        (wimlib.join("libwim-15.dll"), "/wimback/wimlib/libwim-15.dll"),
        (startnet.to_path_buf(), "/Windows/System32/startnet.cmd"),
    ];
    let mut child = Command::new(wimlib.join("wimlib-imagex.exe"))
        .arg("update")
        .arg(boot)
        .arg("1")
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().context("no stdin")?;
    for (from, to) in files {
        writeln!(input, "add \"{}\" \"{to}\"", from.display())?;
    }
    drop(input);
    if !child.wait()?.success() {
        bail!("could not add wimback to {}", boot.display());
    }
    Ok(())
}
