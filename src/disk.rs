//! Disks, partitions and volumes through Win32 calls (WinPE has no PowerShell or WMI),
//! plus the diskpart scripts that change them.

use anyhow::{Context, Result, bail};
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, FVE_E_LOCKED_VOLUME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::*;

const BUS_USB: i32 = 7;
const BUS_FILE_BACKED_VIRTUAL: i32 = 15;

pub struct Disk {
    pub number: u32,
    pub model: String,
    pub size: u64,
    pub bus: i32,
    pub gpt: bool,
    pub parts: Vec<Part>,
}

pub struct Part {
    pub number: u32,
    pub size: u64,
    pub efi: bool,
    pub basic: bool,
    /// Unique partition id, in the byte order Windows stores in MountedDevices.
    pub id: [u8; 16],
}

pub struct Volume {
    pub letter: char,
    pub label: String,
    pub fs: String,
    pub size: u64,
    pub free: u64,
    /// Disk and partition number; None for network, optical and RAM drives.
    pub place: Option<(u32, u32)>,
}

impl Disk {
    /// USB disks, and VHD/VHDX files so that recovery media can be made for a virtual machine.
    pub fn is_usb_or_vhd(&self) -> bool {
        self.bus == BUS_USB || self.bus == BUS_FILE_BACKED_VIRTUAL
    }

    pub fn describe(&self) -> String {
        format!("Disk {}: {} ({})", self.number, self.model, gb(self.size))
    }
}

impl Volume {
    pub fn describe(&self) -> String {
        let fs = if self.fs.is_empty() { "unreadable" } else { &self.fs };
        format!("{}: [{}] {}, {} total, {} free", self.letter, self.label, fs, gb(self.size), gb(self.free))
    }
}

pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn from_wide(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Device {
    fn open(path: &str) -> Option<Device> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let h = unsafe { CreateFileW(wide(path).as_ptr(), 0, share, null(), OPEN_EXISTING, 0, null_mut()) };
        (h != INVALID_HANDLE_VALUE).then_some(Device(h))
    }

    /// Runs a query and returns its output in an 8-byte aligned buffer.
    fn query(&self, code: u32, input: &[u8]) -> Option<Vec<u64>> {
        let mut out = vec![0u64; 4096];
        let mut got = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                input.as_ptr() as *const c_void,
                input.len() as u32,
                out.as_mut_ptr() as *mut c_void,
                (out.len() * 8) as u32,
                &mut got,
                null_mut(),
            )
        };
        (ok != 0).then_some(out)
    }
}

/// Where the data of a file begins on its drive, in clusters; 0 if NTFS keeps it in its own table.
pub fn place_of(file: &Path) -> u64 {
    let extents = Device::open(&file.to_string_lossy()).and_then(|file| file.query(FSCTL_GET_RETRIEVAL_POINTERS, &[0; 8]));
    // RETRIEVAL_POINTERS_BUFFER: number of extents, first cluster in the file, then for each its end in the file and its place.
    extents.map_or(0, |out| if out[0] as u32 > 0 { out[3] } else { 0 })
}

pub fn disks() -> Vec<Disk> {
    (0..64).filter_map(read_disk).collect()
}

pub fn find_disk(number: u32) -> Result<Disk> {
    read_disk(number).with_context(|| format!("disk {number} was not found"))
}

fn read_disk(number: u32) -> Option<Disk> {
    let dev = Device::open(&format!(r"\\.\PhysicalDrive{number}"))?;
    let geometry = dev.query(IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[])?;
    let size = unsafe { &*(geometry.as_ptr() as *const DISK_GEOMETRY_EX) }.DiskSize as u64;

    // An all-zero STORAGE_PROPERTY_QUERY asks for the standard device descriptor.
    let (mut model, mut bus) = (String::from("unknown"), 0);
    if let Some(buf) = dev.query(IOCTL_STORAGE_QUERY_PROPERTY, &[0; 12]) {
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 8) };
        let desc = unsafe { &*(buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
        bus = desc.BusType;
        let text = |offset: u32| {
            let tail = if offset == 0 { &[] } else { bytes.get(offset as usize..).unwrap_or(&[]) };
            let end = tail.iter().position(|&b| b == 0).unwrap_or(0);
            String::from_utf8_lossy(&tail[..end]).trim().to_string()
        };
        model = format!("{} {}", text(desc.VendorIdOffset), text(desc.ProductIdOffset)).trim().to_string();
    }

    let mut disk = Disk { number, model, size, bus, gpt: false, parts: vec![] };
    if let Some(buf) = dev.query(IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[]) {
        let layout = unsafe { &*(buf.as_ptr() as *const DRIVE_LAYOUT_INFORMATION_EX) };
        disk.gpt = layout.PartitionStyle == PARTITION_STYLE_GPT as u32;
        let first = &raw const layout.PartitionEntry as *const PARTITION_INFORMATION_EX;
        for i in 0..layout.PartitionCount as usize {
            let p = unsafe { &*first.add(i) };
            if p.PartitionNumber == 0 {
                continue;
            }
            let mut part = Part {
                number: p.PartitionNumber,
                size: p.PartitionLength as u64,
                efi: false,
                basic: false,
                id: [0; 16],
            };
            if disk.gpt {
                let gpt = unsafe { p.Anonymous.Gpt };
                part.efi = guid_bytes(&gpt.PartitionType) == guid_bytes(&PARTITION_SYSTEM_GUID);
                part.basic = guid_bytes(&gpt.PartitionType) == guid_bytes(&PARTITION_BASIC_DATA_GUID);
                part.id = guid_bytes(&gpt.PartitionId);
            }
            disk.parts.push(part);
        }
    }
    Some(disk)
}

/// True for a hard disk, whose head has to move for every file; false for an SSD or if the disk does not tell.
pub fn has_a_head(number: u32) -> bool {
    let query = [StorageDeviceSeekPenaltyProperty as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let answer = Device::open(&format!(r"\\.\PhysicalDrive{number}")).and_then(|d| d.query(IOCTL_STORAGE_QUERY_PROPERTY, &query));
    // IncursSeekPenalty comes after the version and the size of the answer.
    answer.is_some_and(|answer| answer[1] & 0xff != 0)
}

fn guid_bytes(g: &windows_sys::core::GUID) -> [u8; 16] {
    let mut b = [0; 16];
    b[..4].copy_from_slice(&g.data1.to_le_bytes());
    b[4..6].copy_from_slice(&g.data2.to_le_bytes());
    b[6..8].copy_from_slice(&g.data3.to_le_bytes());
    b[8..].copy_from_slice(&g.data4);
    b
}

fn drive_exists(letter: char) -> bool {
    let mask = unsafe { GetLogicalDrives() };
    mask & (1 << (letter as u32 - 'A' as u32)) != 0
}

pub fn volumes() -> Vec<Volume> {
    ('A'..='Z').filter(|&c| drive_exists(c)).map(read_volume).collect()
}

pub fn find_volume(letter: char) -> Result<Volume> {
    if !drive_exists(letter) {
        bail!("drive {letter}: was not found");
    }
    Ok(read_volume(letter))
}

/// True for a drive that BitLocker has not opened yet.
pub fn is_locked(letter: char) -> bool {
    std::fs::read_dir(format!(r"{letter}:\")).is_err_and(|e| e.raw_os_error() == Some(FVE_E_LOCKED_VOLUME))
}

fn read_volume(letter: char) -> Volume {
    let root = wide(&format!(r"{letter}:\"));
    let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
    let (mut size, mut free) = (0u64, 0u64);
    unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            261,
            null_mut(),
            null_mut(),
            null_mut(),
            fs.as_mut_ptr(),
            261,
        );
        GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut size, &mut free);
    }
    let place = Device::open(&format!(r"\\.\{letter}:"))
        .and_then(|d| d.query(IOCTL_STORAGE_GET_DEVICE_NUMBER, &[]))
        .map(|buf| unsafe { *(buf.as_ptr() as *const STORAGE_DEVICE_NUMBER) })
        .filter(|n| n.DeviceType == FILE_DEVICE_DISK && n.PartitionNumber != u32::MAX)
        .map(|n| (n.DeviceNumber, n.PartitionNumber));
    Volume { letter, label: from_wide(&label), fs: from_wide(&fs), size, free, place }
}

/// A free drive letter, searched from the end of the alphabet.
pub fn free_letter(not: &[char]) -> Result<char> {
    ('D'..='Z')
        .rev()
        .find(|c| !drive_exists(*c) && !not.contains(c))
        .context("no free drive letter")
}

pub fn diskpart(script: &str) -> Result<()> {
    let file = std::env::temp_dir().join(format!("AWBack-{}.txt", std::process::id()));
    std::fs::write(&file, script)?;
    let out = Command::new("diskpart").arg("/s").arg(&file).output();
    let _ = std::fs::remove_file(&file);
    let out = out.context("could not start diskpart")?;
    if !out.status.success() {
        bail!("diskpart failed:\n{}", String::from_utf8_lossy(&out.stdout));
    }
    Ok(())
}
