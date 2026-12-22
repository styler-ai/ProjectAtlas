//! Place the exact parser broker in a private job as part of process creation.
//! The parent can exit before a spawning thread receives the process handle.

#![expect(
    unsafe_code,
    reason = "stable Command cannot set a creation-time job list"
)]

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

/// Own both handles until the session or late launch is dropped.
#[derive(Debug)]
pub(super) struct Child {
    /// Direct child used to observe the broker's reserved exit codes.
    pub(super) process: OwnedHandle,
    /// Only test fixtures created independently of the parser may lack a job.
    _job: Option<OwnedHandle>,
    /// Input passed once to the session writer.
    pub(super) stdin: Option<io::PipeWriter>,
    /// Output passed once to the frame reader.
    pub(super) stdout: Option<io::PipeReader>,
}

impl Child {
    /// Observe termination before reading the exit code, including code 259.
    pub(super) fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        let handle = self.process.as_raw_handle();
        // SAFETY: the owned process handle remains open during both calls.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0;
                check(unsafe { GetExitCodeProcess(handle, &raw mut code) })?;
                Ok(Some(ExitStatus::from_raw(code)))
            }
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Request termination of this broker only. The supervisor still verifies exit.
    pub(super) fn kill(&self) -> io::Result<()> {
        // SAFETY: the raw handle names the owned process throughout the call.
        let result = check(unsafe { TerminateProcess(self.process.as_raw_handle(), 1) });
        if result.is_err() && self.try_wait()?.is_some() {
            return Ok(());
        }
        result
    }
}

#[cfg(test)]
impl From<std::process::Child> for Child {
    fn from(mut child: std::process::Child) -> Self {
        Self {
            stdin: child.stdin.take().map(|p| OwnedHandle::from(p).into()),
            stdout: child.stdout.take().map(|p| OwnedHandle::from(p).into()),
            process: child.into(),
            _job: None,
        }
    }
}

/// Preserve the last OS error immediately after a failed Windows call.
fn check(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Create a non-inheritable lifetime handle before starting any executable.
fn lifetime_job() -> io::Result<OwnedHandle> {
    // SAFETY: null security attributes and name create a private, unnamed job.
    let handle = unsafe { CreateJobObjectW(null(), null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a successful creation transfers one handle to this owner.
    let job = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the buffer matches the selected information class and size.
    check(unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    })?;
    Ok(job)
}

/// Pointer-aligned backing storage for the two creation attributes.
struct Attributes(Vec<usize>);

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: only initialized lists enter this owner. The backing buffer is still live.
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

/// Reject embedded terminators in paths and environment values.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut units: Vec<_> = text.encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "NUL in parser launch",
        ));
    }
    units.push(0);
    Ok(units)
}

/// Use only the supervisor's fixed words, decimal limits and closed test arguments.
fn command_line(command: &Command) -> io::Result<Vec<u16>> {
    let path = command.get_program();
    if !Path::new(path).is_absolute() || path.as_encoded_bytes().contains(&b'"') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid parser executable",
        ));
    }
    let mut line = std::ffi::OsString::from("\"");
    line.push(path);
    line.push("\"");
    for arg in command.get_args() {
        if arg.is_empty()
            || !arg
                .as_encoded_bytes()
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || b"-_:".contains(c))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unexpected parser argument",
            ));
        }
        line.push(" ");
        line.push(arg);
    }
    wide(&line)
}

/// The parser never inherits the host's environment. Fixtures set explicit markers.
fn environment(command: &Command) -> io::Result<Vec<u16>> {
    let mut block = Vec::new();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            let mut entry = name.to_owned();
            entry.push("=");
            entry.push(value);
            block.extend(wide(&entry)?);
        }
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// Redirect only the three child endpoints, preserving the existing diagnostic fence.
pub(super) fn spawn(command: &Command, diagnostics: io::PipeWriter) -> io::Result<Child> {
    let (input, writer) = io::pipe()?;
    let (reader, output) = io::pipe()?;
    let mut child = create(command, [input.into(), output.into(), diagnostics.into()])?;
    child.stdin = Some(writer);
    child.stdout = Some(reader);
    Ok(child)
}

/// Attach the job and allowlist in the same kernel operation that creates the child.
pub(super) fn create(command: &Command, streams: [OwnedHandle; 3]) -> io::Result<Child> {
    create_with_job(
        command,
        streams,
        lifetime_job()?,
        #[cfg(test)]
        || Ok(()),
    )
}

/// Never fall back to an uncontained launch when Windows refuses a job.
pub(super) fn create_with_job(
    command: &Command,
    streams: [OwnedHandle; 3],
    job: OwnedHandle,
    #[cfg(test)] before_creation: impl FnOnce() -> io::Result<()>,
) -> io::Result<Child> {
    let exe = wide(command.get_program())?;
    let mut args = command_line(command)?;
    let directory = command
        .get_current_dir()
        .map(|p| wide(p.as_os_str()))
        .transpose()?;
    let env = environment(command)?;
    let jobs = [job.as_raw_handle()];
    let handles: [HANDLE; 3] = streams.each_ref().map(AsRawHandle::as_raw_handle);
    let mut size = 0;
    // SAFETY: the documented null-buffer call reports the storage needed for two attributes.
    unsafe {
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &raw mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = buffer.as_mut_ptr().cast();
    // SAFETY: pointer-aligned storage covers the queried size until after deletion.
    check(unsafe { InitializeProcThreadAttributeList(list, 2, 0, &raw mut size) })?;
    let _attributes = Attributes(buffer);
    for (key, values) in [
        (PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs.as_slice()),
        (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles.as_slice()),
    ] {
        // SAFETY: both arrays of valid handles outlive the attribute list.
        check(unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                key as usize,
                values.as_ptr().cast(),
                size_of_val(values),
                null_mut(),
                null(),
            )
        })?;
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
        startup.StartupInfo.hStdError,
    ] = handles;
    startup.lpAttributeList = list;
    let mut info = PROCESS_INFORMATION::default();
    let inheritance = projectatlas_core::process_creation::reserve_parser_handles()?;
    // Declare after the guard so errors also close all endpoints before releasing it.
    let endpoints = streams;
    for handle in handles {
        // SAFETY: these are dedicated child endpoints, never the job or the parent's pipe ends.
        check(unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;
    }
    #[cfg(test)]
    before_creation()?;
    // SAFETY: the explicit executable and mutable command line are NUL-terminated.
    // The UTF-16 block, streams, job and extended startup storage stay live across creation.
    check(unsafe {
        CreateProcessW(
            exe.as_ptr(),
            args.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            env.as_ptr().cast(),
            directory.as_ref().map_or(null(), Vec::as_ptr),
            &raw const startup.StartupInfo,
            &raw mut info,
        )
    })?;
    drop(endpoints);
    drop(inheritance);
    // SAFETY: CreateProcessW returned two distinct owned handles on success.
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess) };
    drop(unsafe { OwnedHandle::from_raw_handle(info.hThread) });
    Ok(Child {
        process,
        _job: Some(job),
        stdin: None,
        stdout: None,
    })
}
