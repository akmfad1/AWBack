//! The snapshot a backup reads from. wimlib can make one itself, but does not tell SQL Server about it,
//! and keeps its place to itself, so that nothing else can be read from it.

use crate::{disk, drive_of};
use anyhow::{Context, Result, bail};
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::sync_channel;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoInitializeSecurity, EOAC_NONE, RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::core::GUID;

const SQL_SERVER: GUID = GUID::from_u128(0xa65faa63_5ea8_4ebc_9dbd_a0c4db26912a);

const VSS_CTX_BACKUP: i32 = 0;
const VSS_BT_COPY: i32 = 5;

/// `VSS_SNAPSHOT_PROP` of vss.h.
#[repr(C)]
struct Properties {
    ids: [GUID; 2],
    count: i32,
    device: *mut u16,
    names: [*mut u16; 5],
    provider: GUID,
    attributes: i32,
    created: i64,
    status: i32,
}

type Object = *mut *const usize;

// Numbers of the methods, in the order of vsbackup.h (IVssBackupComponents) and vss.h (IVssAsync).
const RELEASE: usize = 2;
const WAIT: usize = 4;
const QUERY_STATUS: usize = 5;
const INITIALIZE_FOR_BACKUP: usize = 5;
const SET_BACKUP_STATE: usize = 6;
const GATHER_WRITER_METADATA: usize = 9;
const PREPARE_FOR_BACKUP: usize = 14;
const ABORT_BACKUP: usize = 15;
const GATHER_WRITER_STATUS: usize = 16;
const GET_WRITER_STATUS_COUNT: usize = 17;
const GET_WRITER_STATUS: usize = 19;
const BACKUP_COMPLETE: usize = 27;
const SET_CONTEXT: usize = 35;
const START_SNAPSHOT_SET: usize = 36;
const ADD_TO_SNAPSHOT_SET: usize = 37;
const DO_SNAPSHOT_SET: usize = 38;
const GET_SNAPSHOT_PROPERTIES: usize = 42;
const ENABLE_WRITER_CLASSES: usize = 46;

macro_rules! call {
    ($object:expr, $method:expr $(, $type:ty = $value:expr)*) => {{
        let method: unsafe extern "system" fn(Object $(, $type)*) -> i32 = std::mem::transmute(*(*$object.0).add($method));
        method($object.0 $(, $value)*)
    }};
}

struct Com(Object);

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { call!(self, RELEASE) };
    }
}

fn check(code: i32, step: &str) -> Result<()> {
    if code < 0 {
        bail!("{step} failed ({code:#x})");
    }
    Ok(())
}

/// Windows removes the snapshot when this is dropped, or when the program ends in any other way.
pub struct Snapshot {
    vss: Com,
    /// Drive letters and where their snapshots are.
    drives: Vec<(char, String)>,
}

impl Snapshot {
    /// One snapshot of all drives that hold `sources`, at the same moment.
    pub fn new(sources: &[PathBuf]) -> Result<Snapshot> {
        let mut letters = sources.iter().map(|path| Ok(real(path)?.0)).collect::<Result<Vec<_>>>()?;
        letters.sort();
        letters.dedup();
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            // SQL Server has to be allowed to answer. This fails when a backup is tried again, as it is already done.
            CoInitializeSecurity(
                null_mut(),
                -1,
                null(),
                null(),
                RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                null(),
                EOAC_NONE as u32,
                null(),
            );
            // Loaded only here, because WinPE may not have it and the program has to start there.
            let library = LoadLibraryExW(disk::wide("vssapi.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            let create = GetProcAddress(library, c"CreateVssBackupComponentsInternal".as_ptr().cast())
                .context("vssapi.dll could not be used")?;
            let create: unsafe extern "system" fn(*mut Object) -> i32 = std::mem::transmute(create);
            let mut vss = null_mut();
            check(create(&mut vss), "starting the snapshot service")?;
            let mut snapshot = Snapshot { vss: Com(vss), drives: vec![] };
            let result = snapshot.make(&letters);
            if result.is_err() {
                call!(snapshot.vss, ABORT_BACKUP);
            }
            result.map(|_| snapshot)
        }
    }

    unsafe fn make(&mut self, letters: &[char]) -> Result<()> {
        unsafe {
            let vss = &self.vss;
            check(call!(vss, INITIALIZE_FOR_BACKUP, *const u16 = null()), "InitializeForBackup")?;
            check(call!(vss, SET_CONTEXT, i32 = VSS_CTX_BACKUP), "SetContext")?;
            // A copy, which leaves the chain of SQL Server's own backups alone.
            check(call!(vss, SET_BACKUP_STATE, bool = false, bool = false, i32 = VSS_BT_COPY, bool = false), "SetBackupState")?;
            // Only SQL Server: another writer would delete files such as Outlook's *.ost from the snapshot.
            check(call!(vss, ENABLE_WRITER_CLASSES, *const GUID = &SQL_SERVER, u32 = 1), "EnableWriterClasses")?;
            wait(vss, GATHER_WRITER_METADATA, "GatherWriterMetadata")?;
            let mut id = GUID::from_u128(0);
            check(call!(vss, START_SNAPSHOT_SET, *mut GUID = &mut id), "StartSnapshotSet")?;
            let mut ids = vec![];
            for letter in letters {
                let volume = disk::wide(&format!(r"{letter}:\"));
                let any_provider = GUID::from_u128(0);
                let code = call!(vss, ADD_TO_SNAPSHOT_SET, *const u16 = volume.as_ptr(), GUID = any_provider, *mut GUID = &mut id);
                check(code, &format!("a snapshot of {letter}:"))?;
                ids.push(id);
            }
            wait(vss, PREPARE_FOR_BACKUP, "PrepareForBackup")?;
            wait(vss, DO_SNAPSHOT_SET, "DoSnapshotSet")?;
            for (&letter, id) in letters.iter().zip(ids) {
                let mut found: Properties = std::mem::zeroed();
                check(call!(vss, GET_SNAPSHOT_PROPERTIES, GUID = id, *mut Properties = &mut found), "GetSnapshotProperties")?;
                let length = (0..).take_while(|&i| *found.device.add(i) != 0).count();
                self.drives.push((letter, String::from_utf16_lossy(std::slice::from_raw_parts(found.device, length))));
            }
            if let Err(e) = self.sql_server_took_part() {
                println!("WARNING: SQL Server did not prepare its databases; they are saved as after a power cut: {e:#}");
            }
        }
        Ok(())
    }

    unsafe fn sql_server_took_part(&self) -> Result<()> {
        unsafe {
            wait(&self.vss, GATHER_WRITER_STATUS, "GatherWriterStatus")?;
            let mut count = 0;
            check(call!(self.vss, GET_WRITER_STATUS_COUNT, *mut u32 = &mut count), "GetWriterStatusCount")?;
            for i in 0..count {
                let (mut instance, mut writer) = (GUID::from_u128(0), GUID::from_u128(0));
                let (mut name, mut state, mut failure) = (null_mut::<u16>(), 0, 0);
                let code = call!(self.vss, GET_WRITER_STATUS, u32 = i, *mut GUID = &mut instance, *mut GUID = &mut writer,
                    *mut *mut u16 = &mut name, *mut i32 = &mut state, *mut i32 = &mut failure);
                check(code, "GetWriterStatus")?;
                check(failure, "its part of the snapshot")?;
            }
        }
        Ok(())
    }

    /// Where a file or folder is in the snapshot.
    pub fn path(&self, path: &Path) -> Result<PathBuf> {
        let (letter, rest) = real(path)?;
        let (_, device) = self.drives.iter().find(|drive| drive.0 == letter).context("not in the snapshot")?;
        Ok(Path::new(&format!(r"{device}\")).join(rest))
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        if !self.drives.is_empty() {
            // The files are read; a writer that does not hear it gives up waiting by itself.
            let _ = unsafe { wait(&self.vss, BACKUP_COMPLETE, "BackupComplete") };
        }
    }
}

/// Calls a method that works in the background and waits for its end.
unsafe fn wait(vss: &Com, method: usize, step: &str) -> Result<()> {
    unsafe {
        let mut job = null_mut();
        check(call!(vss, method, *mut Object = &mut job), step)?;
        let (job, mut result) = (Com(job), 0);
        check(call!(job, WAIT, u32 = u32::MAX), step)?;
        check(call!(job, QUERY_STATUS, *mut i32 = &mut result, *mut c_void = null_mut()), step)?;
        check(result, step)
    }
}

/// Drive letter and the path on that drive, with links on the way followed.
fn real(path: &Path) -> Result<(char, PathBuf)> {
    let path = path.canonicalize().with_context(|| format!("cannot open {}", path.display()))?;
    let letter = drive_of(&path)?.with_context(|| format!("{} is not on a drive of this computer", path.display()))?;
    Ok((letter, path.components().skip(2).collect()))
}

/// Does `work` while all files of `folders` are opened beside it. Defender holds a file until it has looked at it, new
/// programs for seconds, and wimlib opens one file after the other. Opened before, a file is let through at once.
pub fn with_files_opened_ahead<T>(folders: Vec<PathBuf>, work: impl FnOnce() -> T) -> T {
    let done = AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| open_files(folders, &done));
        let result = work();
        done.store(true, Relaxed);
        result
    })
}

fn open_files(mut folders: Vec<PathBuf>, done: &AtomicBool) {
    let (sender, files) = sync_channel::<PathBuf>(1000);
    let files = Mutex::new(files);
    let next = || files.lock().unwrap().recv();
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                while let Ok(file) = next() {
                    // What cannot be opened is left to wimlib, which reports it.
                    if !done.load(Relaxed) && let Ok(mut file) = OpenOptions::new().read(true).open(file) {
                        let _ = file.read(&mut [0; 65536]);
                    }
                }
            });
        }
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if done.load(Relaxed) {
                    return drop(sender);
                }
                let Ok(found) = entry.metadata() else { continue };
                // Links lead out of the snapshot, and files that are only in OneDrive would be downloaded.
                if found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    continue;
                }
                if found.is_dir() {
                    folders.push(entry.path());
                } else {
                    let _ = sender.send(entry.path());
                }
            }
        }
        drop(sender);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_opened_and_a_long_walk_ends_with_the_work() {
        let folder = std::env::temp_dir().join(format!("AWBack-test-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a/b")).unwrap();
        for i in 0..1500 {
            std::fs::write(folder.join(format!("a/b/{i}.txt")), "x").unwrap();
        }
        open_files(vec![folder.clone()], &AtomicBool::new(false));
        assert_eq!(with_files_opened_ahead(vec![folder.clone()], || 5), 5);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_path_is_split_into_drive_and_rest() {
        let (letter, rest) = real(Path::new(r"C:\Windows\System32")).unwrap();
        assert_eq!((letter, rest.to_string_lossy().to_lowercase()), ('C', r"windows\system32".into()));
        assert_eq!(real(Path::new(r"C:\")).unwrap(), ('C', PathBuf::new()));
    }
}
