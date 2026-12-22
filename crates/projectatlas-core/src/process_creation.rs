//! Coordinate process creation when the native parser makes its pipe ends inheritable.
//! Embedders must also use this boundary for concurrent, broadly inheriting child creation.

use std::io;
#[cfg(all(windows, target_arch = "x86_64"))]
use std::sync::{RwLock, RwLockWriteGuard, TryLockError};

/// Rust serializes its own process creation, but the native job-list launch occurs outside it.
#[cfg(all(windows, target_arch = "x86_64"))]
static INHERITANCE: RwLock<()> = RwLock::new(());

/// Run just the creation call for a process that can inherit handles. Wait outside this scope.
///
/// # Errors
/// Returns the launch error or refuses creation while parser handles could leak.
pub fn with_inherited_handles<T>(create: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    let _shared = INHERITANCE
        .try_read()
        .map_err(|error| unavailable(&error))?;
    create()
}

/// Exclude inheriting spawns until all temporary child endpoints have closed.
///
/// # Errors
/// Refuses concurrent creation instead of retaining a caller past its deadline.
#[cfg(all(windows, target_arch = "x86_64"))]
pub fn reserve_parser_handles() -> io::Result<RwLockWriteGuard<'static, ()>> {
    INHERITANCE.try_write().map_err(|error| unavailable(&error))
}

/// A poisoned gate cannot guarantee that all handles were released.
#[cfg(all(windows, target_arch = "x86_64"))]
fn unavailable<T>(error: &TryLockError<T>) -> io::Error {
    match error {
        TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Windows process handle inheritance is busy",
        ),
        TryLockError::Poisoned(_) => {
            io::Error::other("Windows process handle inheritance state is uncertain")
        }
    }
}
