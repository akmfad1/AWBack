use crate::{backup, confirm_erase, disk, drive_of, system_letter, tool, wim};
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_FLAG_WRITE_THROUGH};
use windows::Win32::Storage::Imapi::{
    BootOptions, EmulationNone, FsiFileSystemISO9660, FsiFileSystemUDF, FsiFileSystems, IBootOptions, IFileSystemImage,
    IMAPI_MEDIA_TYPE_DISK, MsftFileSystemImage, PlatformEFI,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IStream, STGC_DEFAULT, STGM, STGM_CREATE,
    STGM_READ, STGM_WRITE,
};
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
use windows::core::{BSTR, HSTRING};

const STARTNET: &str = "wpeinit\r\n@echo off\r\npath %path%;X:\\AWBack\r\nAWBack rescue{language} || AWBack restore\r\n\
    echo.\r\necho Run \"AWBack restore\" to try again, or \"wpeutil reboot\" to restart.\r\n";

/// Folder of the WinPE add-on.
fn winpe() -> Result<PathBuf> {
    let program_files = std::env::var("ProgramFiles(x86)")?;
    let winpe = PathBuf::from(program_files).join(
        r"Windows Kits\10\Assessment and Deployment Kit\Windows Preinstallation Environment\amd64",
    );
    if !winpe.join(r"en-us\winpe.wim").exists() {
        bail!("install the \"Windows PE add-on for the Windows ADK\" first; not found: {}", winpe.display());
    }
    Ok(winpe)
}

pub fn make_usb(number: u32) -> Result<()> {
    let winpe = winpe()?;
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

    println!("Formatting the USB disk...");
    let letter = disk::free_letter(&[])?;
    // Windows formats FAT32 only up to 32 GB, and UEFI needs FAT32.
    let size = if d.size > 32 << 30 { " size=32000" } else { "" };
    disk::diskpart(&format!(
        "select disk {number}\n\
         clean\n\
         convert mbr noerr\n\
         create partition primary{size}\n\
         format quick fs=fat32 label=\"AWBACK\"\n\
         active\n\
         assign letter={letter}\n"
    ))?;
    write_media(&winpe, Path::new(&format!(r"{letter}:\")))?;
    println!("Recovery disk {letter}: is ready. Start the computer from it once to be sure that it works.");
    Ok(())
}

pub fn make_iso(file: &Path) -> Result<()> {
    // Also keeps a typing error from replacing a backup.
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso")) {
        bail!("the name of the file must end with .iso");
    }
    let winpe = winpe()?;
    // Part of every Windows; the ADK has it only in its Deployment Tools. This one does not wait for a key.
    let windows = PathBuf::from(std::env::var("SystemRoot")?).join("Boot");
    let boot = windows.join(r"DVD\EFI\en-US\efisys_noprompt.bin");
    if !boot.exists() {
        bail!("the boot file for discs was not found: {}", boot.display());
    }
    let (root, partial) = (std::env::temp_dir().join(format!("AWBack-iso-{}", std::process::id())), file.with_extension("iso.partial"));
    let result = write_media(&winpe, &root).and_then(|_| {
        println!("Writing the ISO file...");
        // The boot file starts it, and only one of the same Windows, not the older one of the WinPE add-on.
        fs::copy(windows.join(r"EFI\bootmgr.efi"), root.join("bootmgr.efi"))?;
        write_iso(&root, &boot, &partial).context("could not write the ISO file")?;
        Ok(fs::rename(&partial, file)?)
    });
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_file(&partial);
    result?;
    println!("{} is ready. Start a computer from it once to be sure that it works.", file.display());
    Ok(())
}

/// Writes a folder as a disc image that UEFI computers start from, with the disc writer of Windows.
fn write_iso(root: &Path, boot: &Path, file: &Path) -> windows::core::Result<()> {
    let open = |path: &Path, mode: STGM, create: bool| unsafe {
        SHCreateStreamOnFileEx(&HSTRING::from(path), mode.0, FILE_ATTRIBUTE_NORMAL.0, create, None::<&IStream>)
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let start: IBootOptions = CoCreateInstance(&BootOptions, None, CLSCTX_ALL)?;
        start.AssignBootImage(&open(boot, STGM_READ, false)?)?;
        start.SetPlatformId(PlatformEFI)?;
        start.SetEmulation(EmulationNone)?;

        let image: IFileSystemImage = CoCreateInstance(&MsftFileSystemImage, None, CLSCTX_ALL)?;
        // Without a size limit such as that of a CD.
        image.ChooseImageDefaultsForMediaType(IMAPI_MEDIA_TYPE_DISK)?;
        image.SetFileSystemsToCreate(FsiFileSystems(FsiFileSystemISO9660.0 | FsiFileSystemUDF.0))?;
        image.SetVolumeName(&BSTR::from("AWBACK"))?;
        image.SetBootImageOptions(&start)?;
        image.Root()?.AddTree(&BSTR::from(root.to_string_lossy().as_ref()), false.into())?;
        let out = open(file, STGM_CREATE | STGM_WRITE, true)?;
        image.CreateResultImage()?.ImageStream()?.CopyTo(&out, u64::MAX, None, None)?;
        out.Commit(STGC_DEFAULT)
    }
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
    let work = std::env::temp_dir().join(format!("AWBack-usb-{}", std::process::id()));
    fs::create_dir_all(work.join("mount"))?;
    let result = make_boot_image(winpe, &work).and_then(|boot| {
        fs::create_dir_all(root.join("sources"))?;
        // Otherwise the progress would be that of the memory of Windows, far ahead of a slow USB disk.
        backup::copy("Copying the boot image", &boot, &root.join(r"sources\boot.wim"), FILE_FLAG_WRITE_THROUGH.0)
    });
    let _ = fs::remove_dir_all(&work);
    result
}

fn make_boot_image(winpe: &Path, work: &Path) -> Result<PathBuf> {
    let (boot, startnet) = (work.join("boot.wim"), work.join("startnet.cmd"));
    fs::copy(winpe.join(r"en-us\winpe.wim"), &boot)?;
    add_bitlocker(winpe, &boot, &work.join("mount"))?;
    fs::write(&startnet, STARTNET.replace("{language}", if backup::english() { " --english" } else { "" }))?;
    add_program(&boot, &startnet)?;
    Ok(boot)
}

/// Without these packages WinPE cannot open a backup disk that is encrypted with BitLocker.
fn add_bitlocker(winpe: &Path, boot: &Path, mount: &Path) -> Result<()> {
    println!("Adding BitLocker to WinPE, which takes a few minutes...");
    let (boot, mount) = (boot.display(), mount.display());
    let mount_dir = format!("/MountDir:{mount}");
    let packages = ["WinPE-WMI.cab", r"en-us\WinPE-WMI_en-us.cab", "WinPE-SecureStartup.cab", r"en-us\WinPE-SecureStartup_en-us.cab"];
    // Mounting comes before them and unmounting after them.
    let show = |done: usize| println!("Adding BitLocker to WinPE: {done} of 6 steps ({}%) done", done * 100 / 6);
    tool("dism", &["/Mount-Image", &format!("/ImageFile:{boot}"), "/Index:1", &mount_dir])?;
    show(1);
    let result = packages.iter().zip(2..).try_for_each(|(package, done)| {
        let path = winpe.join("WinPE_OCs").join(package);
        tool("dism", &[&*format!("/Image:{mount}"), "/Add-Package", &format!("/PackagePath:{}", path.display())])?;
        show(done);
        Ok(())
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
        (std::env::current_exe()?, "/AWBack/AWBack.exe"),
        (wimlib.join("wimlib-imagex.exe"), "/AWBack/wimlib/wimlib-imagex.exe"),
        (wimlib.join("libwim-15.dll"), "/AWBack/wimlib/libwim-15.dll"),
        (startnet.to_path_buf(), "/Windows/System32/startnet.cmd"),
    ];
    let mut child = Command::new(wimlib.join("wimlib-imagex.exe"))
        .arg("update")
        .arg(boot)
        .args(["1", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().context("no stdin")?;
    for (from, to) in files {
        writeln!(input, "add \"{}\" \"{to}\"", from.display())?;
    }
    drop(input);
    if !child.wait()?.success() {
        bail!("could not add AWBack to {}", boot.display());
    }
    Ok(())
}
