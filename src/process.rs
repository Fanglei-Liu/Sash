//! Execute one explicit native program with bounded, independent byte streams.
//! Windows requires Rust 1.100 for ChildExt::main_thread_handle.

use crate::diagnose::live::Collector;
pub use crate::diagnose::live::Fragment;
use crate::run::Framework;
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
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

#[derive(Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stream {
    /// All observed bytes if they fit, otherwise the retained prefix.
    pub data: Vec<u8>,
    /// Last observed bytes, separate only when bytes in between were omitted.
    #[serde(default)]
    pub tail: Vec<u8>,
    /// Optional bounded, non-overlapping ranges between prefix and tail.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub focus: Vec<Fragment>,
    /// Bytes observed even after the retention limit. A lower bound on I/O error.
    pub total: u64,
    /// Reached EOF and retained all observed bytes.
    pub complete: bool,
}

#[derive(Default)]
struct Capture {
    data: Vec<u8>,
    tail: VecDeque<u8>,
    total: u64,
    eof: bool,
    collector: Option<Collector>,
}

impl Stream {
    pub(crate) fn first_retained(&self) -> Option<u64> {
        if !self.data.is_empty() {
            Some(0)
        } else if let Some(row) = self.focus.first() {
            Some(row.offset)
        } else {
            (!self.tail.is_empty()).then(|| self.total - self.tail.len() as u64)
        }
    }

    pub(crate) fn validate_focus(&self) -> Result<(), String> {
        if self.focus.is_empty() {
            return Ok(());
        }
        let end = self
            .total
            .checked_sub(self.tail.len() as u64)
            .ok_or("invalid_stream")?;
        if self.complete || !crate::diagnose::live::valid(&self.focus, self.data.len() as u64, end)
        {
            return Err("invalid_stream".into());
        }
        Ok(())
    }
}

impl Capture {
    fn record(&mut self, chunk: &[u8], (prefix, suffix): (usize, usize)) {
        if let Some(c) = &mut self.collector {
            c.record(chunk, self.total, prefix);
        }
        self.total = self.total.saturating_add(chunk.len() as u64);
        let keep = (prefix - self.data.len()).min(chunk.len());
        let (head, rest) = chunk.split_at(keep);
        self.data.extend_from_slice(head);
        if suffix == 0 || rest.is_empty() {
            return;
        }
        // Only bytes beyond the prefix can enter the ring. Evict before
        // appending, so a single huge chunk never grows it past its budget.
        if rest.len() >= suffix {
            self.tail.clear();
            self.tail.extend(&rest[rest.len() - suffix..]);
        } else {
            let evict = self.tail.len().saturating_sub(suffix - rest.len());
            self.tail.drain(..evict);
            self.tail.extend(rest);
        }
    }

    fn finish(mut self) -> Stream {
        let fits = self.total == self.data.len() as u64 + self.tail.len() as u64;
        let mut tail: Vec<u8> = if fits {
            if self.data.is_empty() {
                self.data = self.tail.into();
            } else {
                self.data.extend(self.tail);
            }
            Vec::new()
        } else {
            self.tail.into()
        };
        let (focus, lf) = match self.collector {
            Some(c) if !fits => c.finish(self.total - tail.len() as u64),
            _ => (Vec::new(), None),
        };
        self.data.extend(lf);
        // Give a straddling quote its entire original range. Each byte is
        // stored once, and output can still read across adjacent ranges.
        if let Some(first) = focus.first() {
            if first.offset < self.data.len() as u64 {
                self.data.truncate(first.offset as usize);
            }
        }
        if let Some(last) = focus.last() {
            let overlap = last.end().saturating_sub(self.total - tail.len() as u64);
            tail.drain(..overlap as usize);
        }
        // A saved LF or one quote can close the last hole. Two quotes
        // always have at least a newline between them.
        if self.data.len() as u64
            + tail.len() as u64
            + focus.iter().map(|q| q.text.len() as u64).sum::<u64>()
            == self.total
        {
            for quote in focus {
                self.data.extend_from_slice(quote.text.as_bytes());
            }
            self.data.extend(tail);
            return Stream {
                data: self.data,
                total: self.total,
                complete: self.eof,
                ..Stream::default()
            };
        }
        Stream {
            data: self.data,
            tail,
            focus,
            total: self.total,
            complete: false,
        }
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
    Out = 0,
    Err = 1,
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
    execute_with_tail(program, args, cwd, env, stdin, timeout, (limit, 0))
}

/// Retain separate prefix and additional suffix byte budgets on each pipe.
pub fn execute_with_tail(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    stdin: Vec<u8>,
    timeout: Duration,
    limits: (usize, usize),
) -> Result<Run, String> {
    execute_capture(program, args, cwd, env, stdin, timeout, (limits, None))
}

pub(crate) fn execute_capture(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    stdin: Vec<u8>,
    timeout: Duration,
    capture: ((usize, usize), Option<Framework>),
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
        .envs(env.iter().map(|(key, value)| (key, value)));
    run_command_with_tail(command, stdin, timeout, capture, None)
}

pub(crate) fn run_command(
    command: Command,
    stdin: Vec<u8>,
    timeout: Duration,
    limit: usize,
    stop: Option<&AtomicBool>,
) -> Result<Run, String> {
    run_command_with_tail(command, stdin, timeout, ((limit, 0), None), stop)
}

fn run_command_with_tail(
    mut command: Command,
    stdin: Vec<u8>,
    timeout: Duration,
    (limits, focus): ((usize, usize), Option<Framework>),
    stop: Option<&AtomicBool>,
) -> Result<Run, String> {
    let check_stop = || {
        if stop.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            Err("command_cancelled".to_owned())
        } else {
            Ok(())
        }
    };
    check_stop()?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut deadline = start.checked_add(timeout).ok_or("invalid_timeout")?;
    let mut running = Running::start(command)?;
    let mut captures: [Capture; 2] = std::array::from_fn(|_| Capture {
        collector: focus.map(Collector::new),
        ..Capture::default()
    });
    let mut code = None;
    let mut timed_out = false;
    let mut stdin_complete = stdin.is_empty();
    let rx = pump(&mut running.child, stdin).map_err(|e| format!("pipe_setup: {e}"))?;
    let mut drained = false;
    let mut first_drained_wait = cfg!(windows);
    loop {
        // A superseded result needs no pipe drain. Dropping Running also
        // closes the private Windows job when the main child already exited.
        check_stop()?;
        if let Some(status) = running.child.try_wait().map_err(|e| format!("wait: {e}"))? {
            if !timed_out {
                code = status.code();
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
            if timed_out {
                break;
            }
            timed_out = true;
            running.cancel().map_err(|e| format!("cancel: {e}"))?;
            // Give readers a bounded opportunity to observe buffered output
            // after termination, even if a pipe handle escaped the process tree.
            deadline = now + Duration::from_millis(500);
        }
        let tick = deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(5));
        if drained {
            // Windows often closes both pipes just before the job becomes
            // inactive. Check once sooner, then keep the usual cadence for
            // processes that close their pipes and continue working.
            let delay = if first_drained_wait {
                first_drained_wait = false;
                tick.min(Duration::from_millis(2))
            } else {
                tick
            };
            thread::sleep(delay);
            continue;
        }
        match rx.recv_timeout(tick) {
            Ok(Event::Data(pipe, chunk)) => captures[pipe as usize].record(&chunk, limits),
            Ok(Event::Eof(pipe)) => captures[pipe as usize].eof = true,
            Ok(Event::InputWritten) => stdin_complete = true,
            Err(RecvTimeoutError::Disconnected) => drained = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    let [mut stdout, mut stderr] = captures;
    // User output that merely looks like an error should never extend the
    // saved log of a successful command.
    if code == Some(0) {
        stdout.collector = None;
        stderr.collector = None;
    }
    Ok(Run {
        code,
        timed_out,
        elapsed_ms: start.elapsed().as_millis().min(u64::MAX as u128) as u64,
        stdin_complete,
        stdout: stdout.finish(),
        stderr: stderr.finish(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    const MODE: &str = "SASH_PROCESS_TEST_MODE";
    #[cfg(windows)]
    const READY: &str = "SASH_PROCESS_TEST_LOCK";

    #[test]
    fn focused_quotes_survive_every_prefix_and_tail_cut() {
        for expected in [
            "E   critical 数据",
            "a.py:3: RuntimeError: 数据",
            "___ ERROR at setup of test_数据 ___",
            "a.py:3: in f\r\n    data['id']\r\nE   KeyError: 'id'",
        ] {
            check_quote_cuts(expected);
        }
    }

    fn check_quote_cuts(expected: &str) {
        let sample = format!("noise\n{expected}\r\nnotes\n");
        for head in 0..=sample.len() {
            for tail in 0..=sample.len() - head {
                let mut capture = Capture {
                    collector: Some(Collector::new(Framework::Pytest)),
                    eof: true,
                    ..Capture::default()
                };
                for chunk in sample.as_bytes().chunks(3) {
                    capture.record(chunk, (head, tail));
                }
                let s = capture.finish();
                s.validate_focus().unwrap();
                let mut actual = vec![None; sample.len()];
                for (start, bytes) in std::iter::once((0, s.data.as_slice()))
                    .chain(
                        s.focus
                            .iter()
                            .map(|q| (q.offset as usize, q.text.as_bytes())),
                    )
                    .chain([(sample.len() - s.tail.len(), s.tail.as_slice())])
                {
                    for (i, b) in bytes.iter().enumerate() {
                        assert!(actual[start + i].replace(*b).is_none());
                        assert_eq!(*b, sample.as_bytes()[start + i]);
                    }
                }
                for i in (0..head)
                    .chain(sample.len() - tail..sample.len())
                    .chain(6..6 + expected.len())
                {
                    assert!(actual[i].is_some(), "head={head} tail={tail} at {i}");
                }
                assert_eq!(s.complete, actual.iter().all(Option::is_some));
                let prefix = std::str::from_utf8(&s.data).unwrap_or_default();
                let suffix = std::str::from_utf8(&s.tail).unwrap_or_default();
                assert!(
                    s.complete
                        || prefix.contains(&format!("{expected}\r\n"))
                        || suffix.contains(&format!("\n{expected}\r\n"))
                        || s.focus.iter().any(|q| q.text == expected),
                    "lost quote at head={head} tail={tail}"
                );
            }
        }
    }

    fn capture(bytes: &[u8], chunk_size: usize, limits: (usize, usize), eof: bool) -> Stream {
        let mut capture = Capture::default();
        for chunk in bytes.chunks(chunk_size) {
            capture.record(chunk, limits);
            assert!(capture.data.len() <= limits.0);
            assert!(capture.tail.len() <= limits.1);
        }
        capture.eof = eof;
        capture.finish()
    }

    #[test]
    fn zero_budgets_and_legacy_results() {
        let empty = capture(b"", 1, (0, 0), true);
        assert!(empty.complete && empty.data.is_empty() && empty.tail.is_empty());
        let omitted = capture(b"ABC", 1, (0, 0), true);
        assert_eq!(omitted.total, 3);
        assert!(!omitted.complete && omitted.data.is_empty() && omitted.tail.is_empty());
        let head = capture(b"ABC", 2, (2, 0), true);
        assert_eq!(head.data, b"AB");
        assert!(!head.complete && head.tail.is_empty());
        let end = capture(b"ABC", 2, (0, 2), true);
        assert_eq!(end.tail, b"BC");
        assert!(!end.complete && end.data.is_empty());
        let old: Stream =
            serde_json::from_str(r#"{"data":[65],"total":1,"complete":true}"#).unwrap();
        assert!(old.tail.is_empty());
    }

    #[test]
    fn exactly_fitting_bytes_are_contiguous_but_still_require_eof() {
        for limits in [(0, 6), (2, 4), (6, 0), (4, 9)] {
            for eof in [false, true] {
                let stream = capture(b"abcdef", 3, limits, eof);
                assert_eq!(stream.total, 6);
                assert_eq!(stream.complete, eof);
                assert_eq!(stream.data, b"abcdef");
                assert!(stream.tail.is_empty());
            }
        }
        let gap = capture(b"abcdefg", 3, (2, 4), true);
        assert_eq!(gap.data, b"ab");
        assert_eq!(gap.tail, b"defg");
        assert!(!gap.complete);
    }

    #[test]
    fn ring_wrap_and_oversized_chunks_keep_the_same_binary_suffix() {
        let raw: Vec<_> = (0u8..=255).cycle().take(130_001).collect();
        for chunk_size in [1, 17, 511, 512, 513, 32 * 1024, raw.len()] {
            let stream = capture(&raw, chunk_size, (33, 512), true);
            assert_eq!(stream.data, raw[..33]);
            assert_eq!(stream.tail, raw[raw.len() - 512..]);
            assert_eq!(stream.total, raw.len() as u64);
            assert!(!stream.complete);
        }
    }

    #[test]
    fn pipe_read_errors_never_imply_eof() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("synthetic pipe failure"))
            }
        }
        let (tx, rx) = mpsc::sync_channel(8);
        drain(io::Cursor::new(b"abc").chain(Failed), Pipe::Out, tx).unwrap();
        let mut capture = Capture::default();
        for event in rx {
            match event {
                Event::Data(_, chunk) => capture.record(&chunk, (1, 2)),
                Event::Eof(_) => capture.eof = true,
                Event::InputWritten => unreachable!(),
            }
        }
        let stream = capture.finish();
        assert_eq!(stream.data, b"abc");
        assert!(stream.tail.is_empty() && !stream.complete);
    }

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
            "two_tails" => {
                io::stdout().write_all(b"ordinary output.OUT").unwrap();
                io::stdout().flush().unwrap();
                io::stderr().write_all(b"failure details.ERR").unwrap();
                process::exit(7);
            }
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
            "sleep" => {
                #[cfg(windows)]
                let _lock = env::var_os(READY).map(|path| {
                    use std::os::windows::fs::OpenOptionsExt;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .share_mode(0)
                        .open(path)
                        .unwrap()
                });
                thread::sleep(Duration::from_secs(30));
            }
            #[cfg(windows)]
            "wide_exit" => process::exit(3010),
            #[cfg(windows)]
            "branch" | "silent_branch" => {
                // Deliberately let the main process exit before the descendant.
                let output = if mode == "branch" {
                    Stdio::inherit
                } else {
                    Stdio::null
                };
                #[allow(clippy::zombie_processes)]
                let _descendant = Command::new(env::current_exe().unwrap())
                    .args(fixture_args())
                    .env(MODE, "sleep")
                    .stdin(Stdio::null())
                    .stdout(output())
                    .stderr(output())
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
    fn native_execution_retains_each_tail_independently() {
        let run = execute_with_tail(
            &env::current_exe().unwrap(),
            &fixture_args(),
            &env::current_dir().unwrap(),
            &[(MODE.into(), "two_tails".into())],
            vec![],
            Duration::from_secs(10),
            (3, 4),
        )
        .unwrap();
        assert_eq!(run.code, Some(7));
        assert_eq!(run.stdout.data.len(), 3);
        assert_eq!(run.stderr.data, b"fai");
        assert_eq!(run.stdout.tail, b".OUT");
        assert_eq!(run.stderr.tail, b".ERR");
        assert!(!run.stdout.complete && !run.stderr.complete);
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
        assert!(run.stdout.tail.is_empty() && run.stderr.tail.is_empty());
    }

    #[test]
    fn cancelled_command_is_not_spawned() {
        let result = run_command(
            Command::new(""),
            vec![],
            Duration::from_secs(5),
            128,
            Some(&AtomicBool::new(true)),
        );
        assert_eq!(result.unwrap_err(), "command_cancelled");
    }

    #[cfg(windows)]
    #[test]
    fn cancellation_releases_a_live_descendant_and_its_pipes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locked");
        let stop = AtomicBool::new(false);
        let mut command = Command::new(env::current_exe().unwrap());
        command
            .args(fixture_args())
            .env(MODE, "branch")
            .env(READY, &path);
        thread::scope(|scope| {
            scope.spawn(|| {
                let deadline = Instant::now() + Duration::from_secs(10);
                while !path.exists() {
                    assert!(Instant::now() < deadline, "descendant did not start");
                    thread::sleep(Duration::from_millis(5));
                }
                stop.store(true, Ordering::Relaxed);
            });
            let result = run_command(command, vec![], Duration::from_secs(15), 128, Some(&stop));
            assert_eq!(result.unwrap_err(), "command_cancelled");
        });
        // Job termination can return before Windows closes every handle.
        let deadline = Instant::now() + Duration::from_secs(5);
        while let Err(error) = std::fs::remove_file(&path) {
            assert!(
                Instant::now() < deadline,
                "descendant still holds lock: {error}"
            );
            thread::sleep(Duration::from_millis(5));
        }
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
    fn drained_pipes_still_wait_for_a_silent_descendant() {
        let run = invoke("silent_branch", vec![], Duration::from_secs(3), 1024);
        assert!(run.timed_out);
        assert_eq!(run.code, Some(17));
        assert!(run.stdout.complete && run.stderr.complete);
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
