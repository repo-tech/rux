use std::io;
use std::path::Path;
use std::time::Duration;

const GUEST_READY_MARKER: &[u8] = b"__RUX_GUEST_READY__";
#[cfg(windows)]
const MAX_CONSOLE_BUFFER: usize = 16 * 1024 * 1024;
const MAX_COMMAND_BYTES: usize = 1024 * 1024;
const MAX_SERIAL_LINE_BYTES: usize = 3072;
const MAX_ERROR_CONTEXT_BYTES: usize = 8192;
#[cfg(windows)]
static CONSOLE_INTERRUPT_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static CONSOLE_INTERRUPT_HANDLER_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
unsafe extern "system" fn handle_console_interrupt(event: u32) -> i32 {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};

    if event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT {
        CONSOLE_INTERRUPT_PENDING.store(true, std::sync::atomic::Ordering::Release);
        1
    } else {
        0
    }
}

fn write_guest_interrupt(writer: &mut impl std::io::Write) -> io::Result<()> {
    writer.write_all(&[0x03])?;
    writer.flush()
}

#[cfg(windows)]
fn cancel_synchronous_io_until_finished(worker: &std::thread::JoinHandle<()>) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::HANDLE, System::IO::CancelSynchronousIo};

    retry_synchronous_io_cancellation(
        || worker.is_finished(),
        || {
            // SAFETY: the JoinHandle owns a live handle to this process's worker thread.
            if unsafe { CancelSynchronousIo(worker.as_raw_handle() as HANDLE) } != 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error().raw_os_error().unwrap_or(1))
            }
        },
    )
    .map_err(io::Error::from_raw_os_error)
}

fn retry_synchronous_io_cancellation(
    mut is_finished: impl FnMut() -> bool,
    mut cancel: impl FnMut() -> Result<(), i32>,
) -> Result<(), i32> {
    while !is_finished() {
        match cancel() {
            Ok(()) => return Ok(()),
            // ERROR_NOT_FOUND means the worker was between synchronous reads.
            // Retry so it cannot start another blocking read after teardown.
            Err(1168) => std::thread::yield_now(),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(windows)]
struct CancelableWorker(Option<std::thread::JoinHandle<()>>);

#[cfg(windows)]
impl CancelableWorker {
    fn new(worker: std::thread::JoinHandle<()>) -> Self {
        Self(Some(worker))
    }

    fn is_finished(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
    }

    fn join(mut self) -> io::Result<()> {
        self.join_inner()
    }

    fn cancel_and_join(mut self) -> io::Result<()> {
        if let Some(worker) = &self.0 {
            cancel_synchronous_io_until_finished(worker)?;
        }
        self.join_inner()
    }

    fn join_inner(&mut self) -> io::Result<()> {
        self.0
            .take()
            .expect("worker handle is present until joined")
            .join()
            .map_err(|_| io::Error::other("console worker thread panicked"))
    }
}

#[cfg(windows)]
impl Drop for CancelableWorker {
    fn drop(&mut self) {
        if let Some(worker) = self.0.take() {
            let canceled = cancel_synchronous_io_until_finished(&worker).is_ok();
            if canceled || worker.is_finished() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(windows)]
struct ConsoleInterruptHandler {
    registered: bool,
}

#[cfg(windows)]
impl ConsoleInterruptHandler {
    fn register() -> io::Result<Self> {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

        CONSOLE_INTERRUPT_HANDLER_ACTIVE
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "another interactive guest console already owns the process interrupt handler",
                )
            })?;
        CONSOLE_INTERRUPT_PENDING.store(false, std::sync::atomic::Ordering::Release);
        if unsafe { SetConsoleCtrlHandler(Some(handle_console_interrupt), 1) } == 0 {
            CONSOLE_INTERRUPT_HANDLER_ACTIVE.store(false, std::sync::atomic::Ordering::Release);
            return Err(io::Error::last_os_error());
        }
        Ok(Self { registered: true })
    }

    fn unregister(mut self) -> io::Result<()> {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

        if unsafe { SetConsoleCtrlHandler(Some(handle_console_interrupt), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        self.registered = false;
        CONSOLE_INTERRUPT_PENDING.store(false, std::sync::atomic::Ordering::Release);
        CONSOLE_INTERRUPT_HANDLER_ACTIVE.store(false, std::sync::atomic::Ordering::Release);
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for ConsoleInterruptHandler {
    fn drop(&mut self) {
        if self.registered {
            use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

            if unsafe { SetConsoleCtrlHandler(Some(handle_console_interrupt), 0) } != 0 {
                CONSOLE_INTERRUPT_PENDING.store(false, std::sync::atomic::Ordering::Release);
                CONSOLE_INTERRUPT_HANDLER_ACTIVE.store(false, std::sync::atomic::Ordering::Release);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCommandOutput {
    pub stdout: Vec<u8>,
    pub exit_code: i32,
}

pub struct HcsSerialListener {
    #[cfg(windows)]
    pipe: std::fs::File,
}

pub struct HcsSerialConsole {
    #[cfg(windows)]
    pipe: std::fs::File,
    #[cfg(windows)]
    capture: Option<std::fs::File>,
    #[cfg(windows)]
    pending: Vec<u8>,
    serial_tail: Vec<u8>,
    serial_bytes_read: usize,
}

impl HcsSerialListener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        validate_pipe_path(path)?;
        #[cfg(windows)]
        {
            use std::os::windows::io::FromRawHandle;
            use windows_sys::Win32::{
                Foundation::INVALID_HANDLE_VALUE,
                Security::SECURITY_ATTRIBUTES,
                Storage::FileSystem::PIPE_ACCESS_DUPLEX,
                System::Pipes::{
                    CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
                },
            };

            let pipe_name = wide_path(path)?;
            let handle = unsafe {
                CreateNamedPipeW(
                    pipe_name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    std::ptr::null::<SECURITY_ATTRIBUTES>(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let pipe = unsafe { std::fs::File::from_raw_handle(handle) };
            Ok(Self { pipe })
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    /// Accepts a single client connection on this named pipe and returns the
    /// raw duplex handle for control-plane IPC.
    #[cfg(windows)]
    pub fn accept_raw(self, timeout: Duration) -> io::Result<std::fs::File> {
        let console = self.accept(timeout)?;
        Ok(console.pipe)
    }

    pub fn accept(self, timeout: Duration) -> io::Result<HcsSerialConsole> {
        #[cfg(windows)]
        {
            use std::{os::windows::io::AsRawHandle, sync::mpsc, thread};
            use windows_sys::Win32::{
                Foundation::{GetLastError, HANDLE},
                System::Pipes::ConnectNamedPipe,
            };

            let (sender, receiver) = mpsc::sync_channel(1);
            let worker = CancelableWorker::new(thread::spawn(move || {
                let result = unsafe {
                    if ConnectNamedPipe(self.pipe.as_raw_handle() as HANDLE, std::ptr::null_mut())
                        != 0
                        || GetLastError() == 535
                    {
                        Ok(())
                    } else {
                        Err(io::Error::last_os_error())
                    }
                };
                let _ = sender.send((self.pipe, result));
            }));

            match receiver.recv_timeout(timeout) {
                Ok((pipe, result)) => {
                    worker.join()?;
                    result.map(|()| HcsSerialConsole {
                        pipe,
                        capture: None,
                        pending: Vec::new(),
                        serial_tail: Vec::new(),
                        serial_bytes_read: 0,
                    })
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    worker.cancel_and_join().map_err(|error| {
                        io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!(
                                "guest did not connect to the HCS serial pipe before the deadline; cancellation failed: {error}"
                            ),
                        )
                    })?;
                    match receiver.recv() {
                        Ok((_, Err(error))) if error.raw_os_error() == Some(995) => {
                            Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "guest did not connect to the HCS serial pipe before the deadline",
                            ))
                        }
                        Ok((_, Err(error))) => Err(error),
                        Ok((pipe, Ok(()))) => Ok(HcsSerialConsole {
                            pipe,
                            capture: None,
                            pending: Vec::new(),
                            serial_tail: Vec::new(),
                            serial_bytes_read: 0,
                        }),
                        Err(_) => Err(io::Error::new(
                            io::ErrorKind::BrokenPipe,
                            "HCS serial pipe connection worker stopped unexpectedly",
                        )),
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    worker.join()?;
                    Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "HCS serial pipe connection worker stopped unexpectedly",
                    ))
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (self, timeout);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }
}

impl HcsSerialConsole {
    /// Writes every serial byte read from HCS to `path` for post-failure diagnosis.
    pub fn capture_to(&mut self, path: &Path) -> io::Result<()> {
        #[cfg(windows)]
        {
            self.capture = Some(std::fs::File::create(path)?);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    /// Sends a guest-initiated graceful poweroff request over the serial console.
    /// Does not wait for the frame completion marker since the guest halts.
    pub fn request_graceful_poweroff(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            use std::io::Write;
            self.pipe.write_all(b"poweroff\n")?;
            self.pipe.flush()?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = self;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    pub fn wait_ready(&mut self, timeout: Duration) -> io::Result<Vec<u8>> {
        self.read_until(GUEST_READY_MARKER, timeout)
            .map_err(|error| self.with_console_context(error))
    }

    pub fn execute(&mut self, command: &str, timeout: Duration) -> io::Result<GuestCommandOutput> {
        if command.len() > MAX_COMMAND_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "guest command exceeds the 1 MiB limit",
            ));
        }
        if command.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "guest command contains a NUL byte",
            ));
        }

        static NEXT_REQUEST_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let request_id = format!(
            "{:x}-{:x}",
            std::process::id(),
            NEXT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let prefix = format!("\u{1e}RUX_DONE_{request_id}:").into_bytes();
        let suffix = b"\x1f";
        let request = format!(
            "( eval {} ); __rux_status=$?; printf '\\036RUX_DONE_{request_id}:%d\\037' \"$__rux_status\"\n",
            shell_quote(command)
        );
        if request
            .as_bytes()
            .split(|byte| *byte == b'\n')
            .any(|line| line.len() > MAX_SERIAL_LINE_BYTES)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "guest command exceeds the serial terminal line limit; split it into shorter commands",
            ));
        }

        #[cfg(windows)]
        {
            use std::io::Write;
            self.pipe.write_all(request.as_bytes())?;
            self.read_command_result(&prefix, suffix, timeout)
                .map_err(|error| self.with_console_context(error))
        }
        #[cfg(not(windows))]
        {
            let _ = (self, request, prefix, suffix, timeout);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    fn with_console_context(&self, error: io::Error) -> io::Error {
        if self.serial_tail.is_empty() {
            return error;
        }
        let context = error_context_bytes(&self.serial_tail);
        let output = String::from_utf8_lossy(context);
        let truncated = if self.serial_bytes_read > self.serial_tail.len() {
            format!(
                " (last {} of {} bytes)",
                self.serial_tail.len(),
                self.serial_bytes_read
            )
        } else {
            String::new()
        };
        io::Error::new(
            error.kind(),
            format!("{error}; captured serial output before failure{truncated}:\n{output}"),
        )
    }

    pub fn interactive(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        {
            use std::{io::Write, sync::mpsc, thread};

            let interrupt_handler = ConsoleInterruptHandler::register()?;
            let mut input_pipe = self.pipe.try_clone()?;
            let (sender, receiver) = mpsc::sync_channel(1);
            let input = CancelableWorker::new(thread::spawn(move || {
                let result = io::copy(&mut io::stdin().lock(), &mut input_pipe).map(|_| ());
                let _ = sender.send(result);
            }));
            let console_result = loop {
                if CONSOLE_INTERRUPT_PENDING.swap(false, std::sync::atomic::Ordering::AcqRel) {
                    if let Err(error) = write_guest_interrupt(&mut self.pipe) {
                        break Err(error);
                    }
                }
                let available = match self.read_available() {
                    Ok(available) => available,
                    Err(error) => break Err(error),
                };
                if let Some(bytes) = available {
                    if bytes.is_empty() {
                        break Ok(());
                    }
                    let mut output = io::stdout().lock();
                    if let Err(error) = output.write_all(&bytes).and_then(|_| output.flush()) {
                        break Err(error);
                    }
                } else {
                    match receiver.try_recv() {
                        Ok(result) => break result,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            break Err(io::Error::new(
                                io::ErrorKind::BrokenPipe,
                                "interactive terminal input worker stopped unexpectedly",
                            ));
                        }
                        Err(mpsc::TryRecvError::Empty) if input.is_finished() => break Ok(()),
                        Err(mpsc::TryRecvError::Empty) => {
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
            };
            let input_join = input.cancel_and_join();
            let handler_result = interrupt_handler.unregister();
            let input_result = receiver.try_recv().unwrap_or(Ok(()));
            console_result?;
            input_join.map_err(|error| {
                io::Error::other(format!(
                    "guest console closed but stdin worker could not be canceled: {error}"
                ))
            })?;
            handler_result?;
            match input_result {
                Err(error) if error.raw_os_error() == Some(995) => Ok(()),
                result => result,
            }
        }
        #[cfg(not(windows))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    fn read_until(&mut self, marker: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
        #[cfg(windows)]
        {
            use std::time::Instant;
            let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "console timeout is too large")
            })?;
            loop {
                if let Some(index) = find_bytes(&self.pending, marker) {
                    let output = self.pending[..index].to_vec();
                    self.pending.drain(..index + marker.len());
                    return Ok(output);
                }
                self.read_more(deadline)?;
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (self, marker, timeout);
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "HCS serial consoles require Windows",
            ))
        }
    }

    #[cfg(windows)]
    fn read_command_result(
        &mut self,
        prefix: &[u8],
        suffix: &[u8],
        timeout: Duration,
    ) -> io::Result<GuestCommandOutput> {
        use std::time::Instant;
        let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "console timeout is too large")
        })?;
        loop {
            if let Some(start) = find_bytes(&self.pending, prefix) {
                let status_start = start + prefix.len();
                if let Some(end_relative) = find_bytes(&self.pending[status_start..], suffix) {
                    let end = status_start + end_relative;
                    let status = std::str::from_utf8(&self.pending[status_start..end])
                        .map_err(|error| {
                            io::Error::new(io::ErrorKind::InvalidData, error.to_string())
                        })?
                        .parse::<i32>()
                        .map_err(|error| {
                            io::Error::new(io::ErrorKind::InvalidData, error.to_string())
                        })?;
                    let stdout = self.pending[..start].to_vec();
                    self.pending.drain(..end + suffix.len());
                    return Ok(GuestCommandOutput {
                        stdout,
                        exit_code: status,
                    });
                }
            }
            self.read_more(deadline)?;
        }
    }

    #[cfg(windows)]
    fn read_more(&mut self, deadline: std::time::Instant) -> io::Result<()> {
        if self.pending.len() >= MAX_CONSOLE_BUFFER {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "guest console output exceeded the 16 MiB buffer limit",
            ));
        }
        loop {
            let bytes = self.read_available()?;
            if let Some(bytes) = bytes {
                if bytes.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "guest closed the serial console before completing the request",
                    ));
                }
                self.pending.extend_from_slice(&bytes);
                return Ok(());
            }
            if std::time::Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "guest serial response exceeded the configured timeout",
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(windows)]
    fn read_available(&mut self) -> io::Result<Option<Vec<u8>>> {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        use windows_sys::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};

        let mut available = 0u32;
        let result = unsafe {
            PeekNamedPipe(
                self.pipe.as_raw_handle() as HANDLE,
                std::ptr::null_mut::<c_void>(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        if available == 0 {
            return Ok(None);
        }
        let mut bytes = vec![0u8; (available as usize).min(16 * 1024)];
        let read = std::io::Read::read(&mut self.pipe, &mut bytes)?;
        if read == 0 {
            return Ok(Some(Vec::new()));
        }
        bytes.truncate(read);
        self.serial_bytes_read += bytes.len();
        self.serial_tail.extend_from_slice(&bytes);
        if self.serial_tail.len() > MAX_ERROR_CONTEXT_BYTES {
            let excess = self.serial_tail.len() - MAX_ERROR_CONTEXT_BYTES;
            self.serial_tail.drain(..excess);
        }
        if let Some(capture) = &mut self.capture {
            use std::io::Write;
            capture.write_all(&bytes)?;
            capture.flush()?;
        }
        Ok(Some(bytes))
    }
}

fn validate_pipe_path(path: &Path) -> io::Result<()> {
    let value = path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "HCS serial pipe path must be valid Unicode",
        )
    })?;
    if !value.starts_with(r"\\.\pipe\") || value.len() <= r"\\.\pipe\".len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "HCS serial pipe must be a named pipe under \\\\.\\pipe\\",
        ));
    }
    if value.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "HCS serial pipe path contains a NUL byte",
        ));
    }
    Ok(())
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn error_context_bytes(pending: &[u8]) -> &[u8] {
    &pending[pending.len().saturating_sub(MAX_ERROR_CONTEXT_BYTES)..]
}

#[cfg(windows)]
fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    Ok(path.as_os_str().encode_wide().chain(Some(0)).collect())
}

#[cfg(any(windows, test))]
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_preserves_shell_metacharacters_as_literal_text() {
        assert_eq!(
            shell_quote("printf '%s\\n' \"$HOME\"; echo x"),
            "'printf '\\''%s\\n'\\'' \"$HOME\"; echo x'"
        );
    }

    #[test]
    fn guest_interrupt_is_encoded_as_terminal_ctrl_c() {
        let mut bytes = Vec::new();
        write_guest_interrupt(&mut bytes).expect("write guest interrupt");
        assert_eq!(bytes, [0x03]);
    }

    #[test]
    fn synchronous_io_cancellation_retries_when_worker_is_between_reads() {
        let mut cancellation_attempts = 0;
        let mut finished_checks = 0;
        retry_synchronous_io_cancellation(
            || {
                finished_checks += 1;
                false
            },
            || {
                cancellation_attempts += 1;
                if cancellation_attempts == 1 {
                    Err(1168)
                } else {
                    Ok(())
                }
            },
        )
        .expect("retry cancellation after the no-I/O-pending race");
        assert_eq!(cancellation_attempts, 2);
        assert_eq!(finished_checks, 2);
    }

    #[cfg(windows)]
    #[test]
    fn console_interrupt_handler_registers_and_unregisters() {
        let first = ConsoleInterruptHandler::register().expect("register handler");
        let second = match ConsoleInterruptHandler::register() {
            Ok(_) => panic!("a second console must not replace the process-wide handler owner"),
            Err(error) => error,
        };
        assert_eq!(second.kind(), io::ErrorKind::AlreadyExists);
        first.unregister().expect("unregister handler");
        for _ in 0..3 {
            ConsoleInterruptHandler::register()
                .expect("register handler")
                .unregister()
                .expect("unregister handler");
        }
    }

    #[test]
    fn marker_search_handles_partial_and_absent_markers() {
        assert_eq!(find_bytes(b"boot prefix READY suffix", b"READY"), Some(12));
        assert_eq!(find_bytes(b"partial REA", b"READY"), None);
        assert_eq!(find_bytes(b"", b""), Some(0));
    }

    #[test]
    fn error_context_keeps_the_final_8192_bytes() {
        let mut pending = vec![b'x'; 27_184];
        pending[27_184 - MAX_ERROR_CONTEXT_BYTES..].fill(b'z');
        let context = error_context_bytes(&pending);
        assert_eq!(context.len(), MAX_ERROR_CONTEXT_BYTES);
        assert!(context.iter().all(|byte| *byte == b'z'));
    }

    #[test]
    fn pipe_path_requires_a_local_named_pipe() {
        assert!(validate_pipe_path(Path::new(r"\\.\pipe\rux-console")).is_ok());
        assert!(validate_pipe_path(Path::new(r"C:\temp\rux-console")).is_err());
        assert!(validate_pipe_path(Path::new(r"\\.\pipe\")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn named_pipe_console_runs_a_shell_command_round_trip() {
        use std::{
            io::{BufRead, BufReader, Write},
            os::windows::io::FromRawHandle,
            sync::atomic::{AtomicU64, Ordering},
            thread,
        };
        use windows_sys::Win32::{
            Foundation::{GetLastError, INVALID_HANDLE_VALUE},
            Storage::FileSystem::CreateFileW,
        };

        static NEXT_PIPE: AtomicU64 = AtomicU64::new(0);
        let pipe_path = Path::new(&format!(
            r"\\.\pipe\rux-console-test-{}-{}",
            std::process::id(),
            NEXT_PIPE.fetch_add(1, Ordering::Relaxed)
        ))
        .to_path_buf();
        let listener = HcsSerialListener::bind(&pipe_path).expect("bind serial pipe");
        let accept = thread::spawn(move || listener.accept(Duration::from_secs(2)));

        let pipe_name = wide_path(&pipe_path).expect("encode pipe name");
        let client_handle = loop {
            let handle = unsafe {
                CreateFileW(
                    pipe_name.as_ptr(),
                    0xC0000000,
                    0,
                    std::ptr::null(),
                    3,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                break handle;
            }
            let error = unsafe { GetLastError() };
            if error != 2 && error != 231 {
                panic!("could not connect test client to named pipe");
            }
            thread::sleep(Duration::from_millis(5));
        };
        let mut client = unsafe { std::fs::File::from_raw_handle(client_handle) };
        client
            .write_all(GUEST_READY_MARKER)
            .expect("write boot marker");
        let mut console = accept
            .join()
            .expect("accept worker")
            .expect("accept test client");
        assert!(console
            .wait_ready(Duration::from_secs(1))
            .expect("receive boot marker")
            .is_empty());

        let client_thread = thread::spawn(move || {
            let mut reader = BufReader::new(client);
            let mut request = Vec::new();
            reader
                .read_until(b'\n', &mut request)
                .expect("read command request");
            let request = String::from_utf8(request).expect("utf-8 command");
            let marker_start = request.find("RUX_DONE_").expect("completion marker");
            let id_start = marker_start + "RUX_DONE_".len();
            let id_end = id_start + request[id_start..].find(':').expect("marker separator");
            let response = format!(
                "guest-output\n\x1eRUX_DONE_{}:7\x1f",
                &request[id_start..id_end]
            );
            reader
                .get_mut()
                .write_all(response.as_bytes())
                .expect("write command result");
        });

        let result = console
            .execute("printf 'guest-output'", Duration::from_secs(2))
            .expect("execute guest command");
        client_thread.join().expect("guest response worker");
        assert_eq!(result.stdout, b"guest-output\n");
        assert_eq!(result.exit_code, 7);
    }

    #[cfg(windows)]
    #[test]
    fn named_pipe_accept_respects_its_deadline() {
        static NEXT_PIPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let pipe_path = Path::new(&format!(
            r"\\.\pipe\rux-console-timeout-{}-{}",
            std::process::id(),
            NEXT_PIPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ))
        .to_path_buf();
        let listener = HcsSerialListener::bind(&pipe_path).expect("bind serial pipe");
        let error = match listener.accept(Duration::from_millis(20)) {
            Ok(_) => panic!("accept unexpectedly succeeded without a client"),
            Err(error) => error,
        };
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
