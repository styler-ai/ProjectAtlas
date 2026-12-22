//! Observe an abandoned launch from a process that outlives the supervisor.

use std::io::{BufRead, BufReader};
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, TerminateProcess, WaitForSingleObject,
};

use super::{
    IndexCancellation, PROCESS_LAUNCH_PHASE, ParserSupervisorError, run_bounded_process_spawn_with,
    windows_launch,
};
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Run a single fixture in its own copy of this test binary.
fn fixture(name: &str) -> io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", name, "--nocapture"])
        .stdin(Stdio::null());
    Ok(command)
}

/// A child independent of its input streams, bounded even if an assertion fails.
fn sleeper() -> io::Result<Command> {
    let mut command = fixture("parser_supervisor::tests::blocked_process_spawn_child_fixture")?;
    command.env("PROJECTATLAS_PROCESS_SPAWN_CHILD", "1");
    Ok(command)
}

/// The spawn thread stops between creation and delivery of the process handle.
#[test]
fn exit_during_launch() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("PROJECTATLAS_TEST_EXIT_DURING_LAUNCH").is_none() {
        return Ok(());
    }
    let started = Instant::now();
    let budget = Duration::from_secs(3);
    let result = run_bounded_process_spawn_with(
        sleeper()?,
        started + budget,
        started,
        budget,
        &IndexCancellation::new(),
        |command| {
            let child = windows_launch::create(
                &command,
                [
                    io::stdin().as_handle().try_clone_to_owned()?,
                    io::stdout().as_handle().try_clone_to_owned()?,
                    io::stderr().as_handle().try_clone_to_owned()?,
                ],
            )?;
            writeln!(
                io::stdout(),
                "child={}",
                child.process.as_raw_handle() as usize
            )?;
            loop {
                thread::park();
            }
        },
    );
    if !matches!(
        result,
        Err(ParserSupervisorError::DeadlineExceeded {
            phase: PROCESS_LAUNCH_PHASE
        })
    ) {
        return Err(io::Error::other(format!("wrong launch result: {result:?}")).into());
    }
    writeln!(io::stderr(), "launch deadline")?;
    std::process::exit(0)
}

/// Duplicate the fixture's live child handle without resolving a possibly reused PID.
#[expect(unsafe_code, reason = "DuplicateHandle must name the source process")]
fn observe_child(parent: &std::process::Child, raw: usize) -> io::Result<OwnedHandle> {
    let mut handle = std::ptr::null_mut();
    // SAFETY: the source belongs to our parked fixture and the destination is writable.
    if unsafe {
        DuplicateHandle(
            parent.as_raw_handle(),
            raw as _,
            GetCurrentProcess(),
            &raw mut handle,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the successful call returned a new, owned handle in this process.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// Keep failure cleanup bounded and restricted to a handle from our own fixture.
#[expect(
    unsafe_code,
    reason = "wait on a process handle, including one owned by another parent"
)]
fn exited(process: &impl AsRawHandle, milliseconds: u32) -> bool {
    // SAFETY: the borrowed process handle stays open throughout the wait.
    unsafe { WaitForSingleObject(process.as_raw_handle(), milliseconds) == WAIT_OBJECT_0 }
}

/// Keep the exact fixture handles until normal completion or an early error.
struct Fixture<T: AsRawHandle>(T);

impl<T: AsRawHandle> Drop for Fixture<T> {
    #[expect(
        unsafe_code,
        reason = "terminate only our fixture's own process handle"
    )]
    fn drop(&mut self) {
        if !exited(&self.0, 0) {
            // SAFETY: this is our own child or a duplicate received from its parent.
            unsafe {
                TerminateProcess(self.0.as_raw_handle(), 1);
            }
            let _finished = exited(&self.0, 2000);
        }
    }
}

/// Assert parent exit, direct child exit, two independent EOFs and no collateral termination.
#[test]
fn parent_exit_reaps_a_launch_that_never_returns() -> Result<(), Box<dyn std::error::Error>> {
    let mut parent = Fixture(
        fixture("parser_supervisor::windows_tests::exit_during_launch")?
            .env("PROJECTATLAS_TEST_EXIT_DURING_LAUNCH", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?,
    );
    let parent = &mut parent.0;
    let stdout = parent
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing stdout"))?;
    let stderr = parent
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("missing stderr"))?;
    let (sender, receiver) = mpsc::channel();
    let output = thread::spawn(move || -> io::Result<()> {
        for line in BufReader::new(stdout).lines() {
            if let Some(raw) = line?.strip_prefix("child=") {
                sender
                    .send(raw.parse::<usize>().map_err(io::Error::other)?)
                    .map_err(io::Error::other)?;
            }
        }
        Ok(())
    });
    let errors = thread::spawn(move || io::read_to_string(stderr));
    let child = Fixture(observe_child(
        parent,
        receiver.recv_timeout(Duration::from_secs(8))?,
    )?);
    let mut unrelated = Fixture(
        sleeper()?
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let parent_done = exited(parent, 6000);
    let child_done = exited(&child.0, 2000);
    let deadline = Instant::now() + Duration::from_secs(1);
    while !(output.is_finished() && errors.is_finished()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let out_closed = output.is_finished();
    let err_closed = errors.is_finished();
    let sentinel_alive = unrelated.0.try_wait()?.is_none();
    if sentinel_alive {
        unrelated.0.kill()?;
        if !exited(&unrelated.0, 2000) {
            return Err(io::Error::other("sentinel did not exit").into());
        }
    }
    if !(parent_done && child_done && out_closed && err_closed && sentinel_alive) {
        return Err(io::Error::other(format!(
            "parent exited={parent_done}, child exited={child_done}, stdout EOF={out_closed}, stderr EOF={err_closed}, unrelated alive={sentinel_alive}"
        )).into());
    }
    output
        .join()
        .map_err(|_panic| io::Error::other("stdout drain panicked"))??;
    let diagnostic = errors
        .join()
        .map_err(|_panic| io::Error::other("stderr drain panicked"))??;
    if !parent.try_wait()?.is_some_and(|s| s.success()) || !diagnostic.contains("launch deadline") {
        return Err(
            io::Error::other(format!("parent missed launch deadline: {diagnostic}")).into(),
        );
    }
    Ok(())
}

/// A wrong object type in the job list must prevent every instruction in the child.
#[test]
fn denied_job_attachment_closes_pipes_and_restores_creation()
-> Result<(), Box<dyn std::error::Error>> {
    use projectatlas_core::process_creation::with_inherited_handles;
    let _guard = super::tests::PROCESS_SPAWN_TEST_LOCK
        .lock()
        .map_err(|_poisoned| io::Error::other("process-spawn test lock is poisoned"))?;
    let (input, _writer) = io::pipe()?;
    let (output, out_write) = io::pipe()?;
    let (errors, err_write) = io::pipe()?;
    let (invalid_job, _peer) = io::pipe()?;
    let mut attempted = false;
    let result = windows_launch::create_with_job(
        &sleeper()?,
        [input.into(), out_write.into(), err_write.into()],
        invalid_job.into(),
        || {
            let competing = thread::spawn(|| {
                with_inherited_handles(|| {
                    sleeper()?
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map(Fixture)
                })
            });
            let outcome = competing
                .join()
                .map_err(|_panic| io::Error::other("concurrent launch panicked"))?;
            attempted = matches!(outcome, Err(ref e) if e.kind() == io::ErrorKind::WouldBlock);
            Ok(())
        },
    );
    if !attempted
        || result
            .as_ref()
            .err()
            .and_then(io::Error::raw_os_error)
            .is_none()
    {
        return Err(io::Error::other(format!(
            "invalid job was not refused at creation: {result:?}"
        ))
        .into());
    }
    let mut peer = Fixture(with_inherited_handles(|| {
        sleeper()?
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    })?);
    let (sent, received) = mpsc::channel();
    for stream in [output, errors] {
        let sent = sent.clone();
        thread::spawn(move || {
            let _reported = sent.send(io::read_to_string(stream));
        });
    }
    for _ in 0..2 {
        if !received.recv_timeout(Duration::from_secs(2))??.is_empty() {
            return Err(io::Error::other("uncontained child produced output").into());
        }
    }
    if peer.0.try_wait()?.is_some() {
        return Err(io::Error::other("unrelated child did not survive failed launch").into());
    }
    Ok(())
}
