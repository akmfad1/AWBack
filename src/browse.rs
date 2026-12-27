//! Reads the file tree of a backup through libwim-15.dll. The text output of `wimlib-imagex dir` is no use
//! for this: it replaces every character outside the console code page with '?'.

use crate::{disk::wide, wim};
use anyhow::{Context, Result, bail};
use std::ffi::{c_int, c_void};
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

const RECURSIVE: c_int = 1;
const CHILDREN: c_int = 2;
/// Returned by the callback to end a search early.
const ENOUGH: c_int = -1;

pub struct Entry {
    /// Path inside the backup, such as `\Users\me\a.txt`.
    pub path: String,
    pub dir: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
}

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i32,
}

/// `struct wimlib_dir_entry` of wimlib.h, with the first element of its `streams` array.
#[repr(C)]
struct DirEntry {
    filename: *const u16,
    dos_name: *const u16,
    full_path: *const u16,
    depth: usize,
    security_descriptor: *const u8,
    security_descriptor_size: usize,
    attributes: u32,
    reparse_tag: u32,
    num_links: u32,
    num_named_streams: u32,
    hard_link_group_id: u64,
    creation_time: Timespec,
    last_write_time: Timespec,
    last_access_time: Timespec,
    unix: [u32; 4],
    object_id: [[u8; 16]; 4],
    time_high: [i32; 3],
    reserved2: i32,
    reserved: [u64; 4],
    stream_name: *const u16,
    stream_size: u64,
}

type Callback = unsafe extern "C" fn(*const DirEntry, *mut c_void) -> c_int;
type OpenWim = unsafe extern "C" fn(*const u16, c_int, *mut *mut c_void) -> c_int;
type IterateDirTree = unsafe extern "C" fn(*mut c_void, c_int, *const u16, c_int, Callback, *mut c_void) -> c_int;
type FreeWim = unsafe extern "C" fn(*mut c_void);

/// An open image file. It has to be dropped before a command that changes the file.
pub struct Browser {
    wim: *mut c_void,
    iterate: IterateDirTree,
    free: FreeWim,
}

unsafe impl Send for Browser {}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe { (self.free)(self.wim) };
    }
}

struct Found {
    entries: Vec<Entry>,
    /// Lowercase text a name must contain; empty accepts every name.
    text: String,
    limit: usize,
}

impl Browser {
    pub fn open(image: &Path) -> Result<Browser> {
        let dll = wim::dir()?.join("libwim-15.dll");
        let mut handle = null_mut();
        let (code, iterate, free) = unsafe {
            let module = LoadLibraryW(wide(&dll.to_string_lossy()).as_ptr());
            if module.is_null() {
                bail!("could not load {}", dll.display());
            }
            let find = |name: &std::ffi::CStr| {
                GetProcAddress(module, name.as_ptr().cast()).with_context(|| format!("{name:?} is not in libwim"))
            };
            let open: OpenWim = std::mem::transmute(find(c"wimlib_open_wim")?);
            let iterate: IterateDirTree = std::mem::transmute(find(c"wimlib_iterate_dir_tree")?);
            let free: FreeWim = std::mem::transmute(find(c"wimlib_free")?);
            (open(wide(&image.to_string_lossy()).as_ptr(), 0, &mut handle), iterate, free)
        };
        if code != 0 {
            bail!("cannot read {} (wimlib error {code})", image.display());
        }
        Ok(Browser { wim: handle, iterate, free })
    }

    /// Files and folders directly in `folder`, folders first.
    pub fn list(&self, index: u32, folder: &str) -> Result<Vec<Entry>> {
        self.find(index, folder, CHILDREN, "", usize::MAX)
    }

    /// Up to `limit` files and folders whose name contains `text`.
    pub fn search(&self, index: u32, text: &str, limit: usize) -> Result<Vec<Entry>> {
        self.find(index, "\\", RECURSIVE, text, limit)
    }

    fn find(&self, index: u32, folder: &str, flags: c_int, text: &str, limit: usize) -> Result<Vec<Entry>> {
        let mut found = Found { entries: vec![], text: text.to_lowercase(), limit };
        let context = (&raw mut found).cast();
        let code =
            unsafe { (self.iterate)(self.wim, index as c_int, wide(folder).as_ptr(), flags, collect, context) };
        if code != 0 && code != ENOUGH {
            bail!("cannot read {folder} in backup {index} (wimlib error {code})");
        }
        found.entries.sort_by_cached_key(|e| (!e.dir, e.path.to_lowercase()));
        Ok(found.entries)
    }
}

unsafe extern "C" fn collect(entry: *const DirEntry, context: *mut c_void) -> c_int {
    let (entry, found) = unsafe { (&*entry, &mut *context.cast::<Found>()) };
    // Only the root folder has no name.
    if entry.filename.is_null() || !text_of(entry.filename).to_lowercase().contains(&found.text) {
        return 0;
    }
    if found.entries.len() == found.limit {
        return ENOUGH;
    }
    found.entries.push(Entry {
        path: text_of(entry.full_path),
        dir: entry.attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        size: entry.stream_size,
        modified: entry.last_write_time.sec,
    });
    0
}

fn text_of(s: *const u16) -> String {
    let len = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, len) })
}
