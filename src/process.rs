//! Execute one explicit native program with bounded, independent byte streams.
//! Windows requires Rust 1.100 for ChildExt::main_thread_handle.

use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError, SyncSender},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Run {
    /// The main program's observed exit code before any forced termination.
    pub code: Option<i32>,
    pub timed_out: bool,
    pub elapsed_ms: u64,
    /// Every byte was written to the pipe. The program may have read less.
    pub stdin_complete: bool,
    pub stdout: Stream,
    pub stderr: Stream,
}

impl Run {
    fn stream(&mut self, pipe: Pipe) -> &mut Stream {
        match pipe {
            Pipe::Out => &mut self.stdout,
            Pipe::Err => &mut self.stderr,
        }
    }
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stream {
    pub data: Vec<u8>,
    /// Bytes observed even after the retention limit. A lower bound on I/O error.
    pub total: u64,
    /// Reached EOF and retained all observed bytes.
    pub complete: bool,
}

impl Stream {
    fn record(&mut self, chunk: &[u8], limit: usize) {
        self.total = self.total.saturating_add(chunk.len() as u64);
        let keep = (limit - self.data.len()).min(chunk.len());
        self.data.extend_from_slice(&chunk[..keep]);
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        io,
        mem::size_of_val,
        os::windows::{
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::{ChildExt, CommandExt},
        },
        process::{Child, Command},
        ptr,
    };
    use windows_sys::Win32::System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
            JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
            TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::{ResumeThread, CREATE_NO_WINDOW, CREATE_SUSPENDED},
    };

    pub struct Job(OwnedHandle);

    impl Job {
        pub fn prepare(command: &mut Command) -> io::Result<Self> {
            // SAFETY: null parameters request a private unnamed, non-inherited handle.
            let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the fresh handle is owned exactly once and closed on drop.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
            let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
                BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: the structure and its byte size match the information class.
            let ok = unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    ptr::from_ref(&limits).cast(),
                    size_of_val(&limits) as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
            Ok(job)
        }

        pub fn start(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both borrowed handles remain live. The child was created
            // suspended, so no user code can run before assignment succeeds.
            if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the thread belongs to this specific Child and is borrowed
            // only for the duration of ResumeThread.
            match unsafe { ResumeThread(child.main_thread_handle().as_raw_handle()) } {
                1 => Ok(()),
                u32::MAX => Err(io::Error::last_os_error()),
                _ => Err(io::Error::other("unexpected main thread suspend count")),
            }
        }

        pub fn active(&self) -> io::Result<bool> {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            let size = size_of_val(&info) as u32;
            // SAFETY: the mutable result buffer has exactly the requested type and size.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    ptr::from_mut(&mut info).cast(),
                    size,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(info.ActiveProcesses != 0)
        }

        pub fn cancel(&self) -> io::Result<()> {
            // SAFETY: this is the private job created for this invocation.
            if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
}

struct Running {
    child: Child,
    #[cfg(windows)]
    job: windows::Job,
}

impl Running {
    fn start(mut command: Command) -> Result<Self, String> {
        #[cfg(windows)]
        let job = windows::Job::prepare(&mut command).map_err(|e| format!("job_create: {e}"))?;
        let running = Self {
            child: command.spawn().map_err(|e| format!("spawn: {e}"))?,
            #[cfg(windows)]
            job,
        };
        #[cfg(windows)]
        running
            .job
            .start(&running.child)
            .map_err(|e| format!("job_start: {e}"))?;
        Ok(running)
    }

    fn descendants_running(&self) -> io::Result<bool> {
        #[cfg(windows)]
        {
            self.job.active()
        }
        #[cfg(not(windows))]
        Ok(false)
    }

    fn cancel(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            self.job.cancel()
        }
        // Other platforms currently own only the direct child. Never signal
        // a process identified by a numeric PID after it may have been reaped.
        #[cfg(not(windows))]
        self.child.kill()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // This also covers a suspended child if assignment to the job failed.
        // The Windows job handle closes after this method, killing any remainder.
        if self.child.try_wait().ok().flatten().is_some() {
            return;
        }
        #[cfg(windows)]
        let _ = self.child.kill();
        #[cfg(not(windows))]
        if self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}

#[derive(Clone, Copy)]
enum Pipe {
    Out,
    Err,
}

enum Event {
    Data(Pipe, Vec<u8>),
    Eof(Pipe),
    InputWritten,
}

fn drain(
    mut reader: impl Read + Send + 'static,
    pipe: Pipe,
    tx: SyncSender<Event>,
) -> io::Result<()> {
    let _reader = thread::Builder::new().spawn(move || {
        let mut buf = [0; 32 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Event::Eof(pipe));
                    break;
                }
                Ok(n) => {
                    if tx.send(Event::Data(pipe, buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break, // No EOF event: stream stays incomplete.
            }
        }
    })?;
    Ok(())
}

fn pump(child: &mut Child, input: Vec<u8>) -> io::Result<mpsc::Receiver<Event>> {
    // Bound unread queue memory independently of the retained logs.
    let (tx, rx) = mpsc::sync_channel(8);
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("missing stderr"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("missing stdin"))?;
    drain(stdout, Pipe::Out, tx.clone())?;
    drain(stderr, Pipe::Err, tx.clone())?;
    if input.is_empty() {
        drop(stdin);
    } else {
        let _writer = thread::Builder::new().spawn(move || {
            let written = stdin.write_all(&input).is_ok();
            drop(stdin);
            if written {
                let _ = tx.send(Event::InputWritten);
            }
        })?;
    }
    Ok(rx)
}

fn batch_path(path: &Path) -> bool {
    path.file_name().is_some_and(|n| {
        let lower = n
            .to_string_lossy()
            .trim_end_matches([' ', '.'])
            .to_ascii_lowercase();
        lower.ends_with(".bat") || lower.ends_with(".cmd")
    })
}

#[cfg(windows)]
fn native_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("com"))
}

pub fn execute(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    stdin: Vec<u8>,
    timeout: Duration,
    limit: usize,
) -> Result<Run, String> {
    if timeout.is_zero() {
        return Err("invalid_timeout".into());
    }
    if !program.is_absolute() || !cwd.is_absolute() || !cwd.is_dir() {
        return Err("absolute_program_and_working_directory_required".into());
    }
    if batch_path(program) {
        return Err("batch_file_unsupported".into());
    }
    let target = program
        .canonicalize()
        .map_err(|e| format!("program: {e}"))?;
    #[cfg(windows)]
    if !native_extension(program) || !native_extension(&target) {
        return Err("native_program_required".into());
    }
    if !target.is_file() || batch_path(&target) {
        return Err("native_program_required".into());
    }
    if args.iter().any(|arg| arg.contains('\0'))
        || env
            .iter()
            .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
    {
        return Err("invalid_argument_or_environment".into());
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run_command(command, stdin, timeout, limit)
}

pub(crate) fn run_command(
    mut command: Command,
    stdin: Vec<u8>,
    timeout: Duration,
    limit: usize,
) -> Result<Run, String> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut deadline = start.checked_add(timeout).ok_or("invalid_timeout")?;
    let mut running = Running::start(command)?;
    let mut run = Run {
        code: None,
        timed_out: false,
        elapsed_ms: 0,
        stdin_complete: stdin.is_empty(),
        stdout: Stream::default(),
        stderr: Stream::default(),
    };
    let rx = pump(&mut running.child, stdin).map_err(|e| format!("pipe_setup: {e}"))?;
    let mut drained = false;
    loop {
        if let Some(status) = running.child.try_wait().map_err(|e| format!("wait: {e}"))? {
            if !run.timed_out {
                run.code = status.code();
            }
            if drained
                && !running
                    .descendants_running()
                    .map_err(|e| format!("job_query: {e}"))?
            {
                break;
            }
        }
        let now = Instant::now();
        if now >= deadline {
            if run.timed_out {
                break;
            }
            run.timed_out = true;
            running.cancel().map_err(|e| format!("cancel: {e}"))?;
            // Give readers a bounded opportunity to observe buffered output
            // after termination, even if a pipe handle escaped the process tree.
            deadline = now + Duration::from_millis(500);
        }
        let tick = deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(5));
        if drained {
            thread::sleep(tick);
            continue;
        }
        match rx.recv_timeout(tick) {
            Ok(Event::Data(pipe, chunk)) => run.stream(pipe).record(&chunk, limit),
            Ok(Event::Eof(pipe)) => {
                let capture = run.stream(pipe);
                capture.complete = capture.data.len() as u64 == capture.total;
            }
            Ok(Event::InputWritten) => run.stdin_complete = true,
            Err(RecvTimeoutError::Disconnected) => drained = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    run.elapsed_ms = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    const MODE: &str = "SASH_PROCESS_TEST_MODE";

    fn fixture_args() -> Vec<String> {
        let (_, tests) = module_path!().split_once("::").unwrap();
        vec![
            "--exact".into(),
            format!("{tests}::worker"),
            "--ignored".into(),
            "--nocapture".into(),
            "--test-threads=1".into(),
        ]
    }

    // The test executable doubles as a portable child, avoiding any shell or
    // dependence on which interpreters the runner has installed.
    #[test]
    #[ignore = "helper process invoked by the executor tests"]
    fn worker() {
        let Ok(mode) = env::var(MODE) else { return };
        match mode.as_str() {
            "copy" => {
                io::copy(&mut io::stdin().lock(), &mut io::stderr().lock()).unwrap();
                process::exit(124);
            }
            "flood" => {
                let mut out = io::stdout().lock();
                let mut err = io::stderr().lock();
                for _ in 0..1025 {
                    out.write_all(&[b'x'; 16 * 1024]).unwrap();
                    err.write_all(&[b'y'; 16 * 1024]).unwrap();
                }
                out.flush().unwrap();
                err.flush().unwrap();
                let count = io::copy(&mut io::stdin().lock(), &mut io::sink()).unwrap();
                process::exit(if count == 512 * 1024 { 0 } else { 1 });
            }
            "sleep" => thread::sleep(Duration::from_secs(30)),
            #[cfg(windows)]
            "wide_exit" => process::exit(3010),
            #[cfg(windows)]
            "branch" => {
                // Deliberately let the main process exit before the descendant.
                #[allow(clippy::zombie_processes)]
                let _descendant = Command::new(env::current_exe().unwrap())
                    .args(fixture_args())
                    .env(MODE, "sleep")
                    .stdin(Stdio::null())
                    .stdout(Stdio::inherit())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap();
                process::exit(17);
            }
            _ => panic!("unknown process fixture"),
        }
    }

    fn invoke(mode: &str, stdin: Vec<u8>, timeout: Duration, limit: usize) -> Run {
        execute(
            &env::current_exe().unwrap(),
            &fixture_args(),
            &env::current_dir().unwrap(),
            &[(MODE.into(), mode.into())],
            stdin,
            timeout,
            limit,
        )
        .unwrap()
    }

    #[test]
    fn voluntary_124_preserves_binary_input_and_is_not_timeout() {
        let data = vec![0, 1, 255, b'\n', 0];
        let run = invoke("copy", data.clone(), Duration::from_secs(10), 1024);
        assert_eq!(run.code, Some(124));
        assert!(!run.timed_out && run.stdin_complete);
        assert!(run.stderr.complete);
        assert_eq!(run.stderr.data, data);
    }

    #[test]
    fn drains_beyond_independent_limits_even_while_stdin_blocks() {
        let run = invoke("flood", vec![42; 512 * 1024], Duration::from_secs(20), 97);
        assert_eq!(run.code, Some(0));
        assert!(run.stdin_complete && !run.timed_out);
        assert!(!run.stdout.complete && !run.stderr.complete);
        // libtest also writes its own preamble to stdout.
        assert!(run.stdout.total >= 1025 * 16 * 1024);
        assert_eq!(run.stderr.total, 1025 * 16 * 1024);
        assert_eq!(run.stdout.data.len(), 97);
        assert_eq!(run.stderr.data, [b'y'; 97]);
    }

    #[test]
    fn timeout_interrupts_blocked_input() {
        let run = invoke(
            "sleep",
            vec![1; 4 * 1024 * 1024],
            Duration::from_millis(300),
            80,
        );
        assert!(run.timed_out && !run.stdin_complete);
        assert_eq!(run.code, None);
        assert!(run.elapsed_ms < 10_000);
    }

    #[cfg(windows)]
    #[test]
    fn native_exit_codes_and_descendant_pipe_timeout() {
        let run = invoke("wide_exit", vec![], Duration::from_secs(10), 1024);
        assert_eq!(run.code, Some(3010));
        let run = invoke("branch", vec![], Duration::from_secs(3), 1024);
        assert!(run.timed_out);
        assert_eq!(run.code, Some(17));
        assert!(run.stdout.complete && run.stderr.complete);
        assert!(run.elapsed_ms < 10_000);
    }

    #[test]
    fn no_implicit_shell_or_path_search() {
        let cwd = env::current_dir().unwrap();
        for program in [cwd.join("file.CmD"), cwd.join("file.bat"), "git".into()] {
            assert!(execute(&program, &[], &cwd, &[], vec![], Duration::from_secs(2), 0).is_err());
        }
    }
}
