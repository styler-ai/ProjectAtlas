//! Pin the Windows database object without borrowing SQLite's handle across calls.

use rusqlite::{Connection, ffi};
use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::Arc;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
};

/// Use the entire identifier, including the volume and both halves of a `ReFS` ID.
type Key = (u64, [u8; 16]);

/// Hold a shared file reference so that the identifier cannot be recycled.
#[derive(Clone, Debug)]
pub(super) struct Witness {
    /// Independent, non-locking handle. Never own or close SQLite's handle.
    file: Arc<File>,
    /// Native identity checked against the SQLite main file on admission.
    pub(super) key: Key,
}

impl Witness {
    /// Bind an independent reference to the actual SQLite main file.
    pub(super) fn capture(connection: &Connection) -> Option<Self> {
        let file = File::open(connection.path()?).ok()?;
        let key = file_key(file.as_raw_handle())?;
        (opened_key(connection)? == key).then(|| Self {
            file: Arc::new(file),
            key,
        })
    }

    /// Require the selected name to resolve to the retained file.
    pub(super) fn matches_path(&self, path: &Path) -> bool {
        File::open(path).is_ok_and(|file| file_key(file.as_raw_handle()) == Some(self.key))
    }

    /// Reject a different opened file even if the original path was restored.
    pub(super) fn matches_connection(&self, connection: &Connection) -> bool {
        opened_key(connection) == Some(self.key)
            && file_key(self.file.as_raw_handle()) == Some(self.key)
            && connection
                .path()
                .is_some_and(|path| self.matches_path(Path::new(path)))
    }
}

/// Read the main VFS handle only during this synchronous connection borrow.
#[allow(
    unsafe_code,
    reason = "SQLite exposes the opened Windows file only through its VFS control"
)]
fn opened_key(connection: &Connection) -> Option<Key> {
    let mut handle: windows_sys::Win32::Foundation::HANDLE = std::ptr::null_mut();
    // SAFETY: the live, exclusively used connection owns the handle. The Windows
    // VFS writes one HANDLE to the supplied slot without retaining the slot.
    let result = unsafe {
        ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_WIN32_GET_HANDLE,
            std::ptr::from_mut(&mut handle).cast(),
        )
    };
    if result != ffi::SQLITE_OK || handle.is_null() {
        return None;
    }
    file_key(handle)
}

/// Query the complete native key without altering handle ownership.
#[allow(
    unsafe_code,
    reason = "The standard Windows file index can truncate 128-bit file IDs"
)]
fn file_key(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<Key> {
    let mut info = FILE_ID_INFO::default();
    let size = u32::try_from(size_of::<FILE_ID_INFO>()).ok()?;
    // SAFETY: the caller keeps the file open. FileIdInfo writes exactly the
    // supplied fixed-size structure and does not retain either argument.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            size,
        )
    };
    (ok != 0).then_some((info.VolumeSerialNumber, info.FileId.Identifier))
}
