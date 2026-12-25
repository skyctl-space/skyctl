//! `ipc.rs` on Windows: the same calls over a named pipe, so that the recorder's and the stacker's side are one code.
//!
//! The pipe's name is made from the path the Unix socket would have (the recorder's settings folder), so two recorders with their own
//! folders do not meet. Remote clients are refused, and the default security of a pipe lets only the same account (and administrators)
//! write to it. The ring's handle is not sent as bytes of ours: the sender duplicates it into the process at the other end of the pipe
//! (whose id the system gives) and sends the number the duplicate has there.
//!
//! Every read and write is overlapped: on a pipe handle opened the plain way, a waiting read would hold back a write from another thread.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{CloseHandle, DuplicateHandle, DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

/// The largest message accepted (a guard against a corrupt stream).
pub const MAX_MESSAGE: usize = 1 << 20;
/// The top bit of a message's length says that eight bytes of handle come before the body.
const HAS_HANDLE: u32 = 0x8000_0000;
const PIPE_BUFFER: u32 = 256 * 1024;

pub type RawRingHandle = RawHandle;

pub fn raw(handle: &crate::RingHandle) -> RawRingHandle { handle.as_raw_handle() }

struct Pipe {
    handle: OwnedHandle,
    /// The listening side's end (the other one connected to it).
    server: bool,
    /// Whole messages only, whichever thread sends.
    write: Mutex<()>,
    down: std::sync::atomic::AtomicBool,
}

/// The connection between the two programs.
#[derive(Clone)]
pub struct Stream(Arc<Pipe>);

impl Stream {
    pub fn try_clone(&self) -> io::Result<Stream> { Ok(self.clone()) }
}

/// The pipe that stands for the socket at `path`: a hash (FNV-1a) of the folder as the system spells it, and the file name.
pub fn pipe_name(path: &Path) -> String {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let folder = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let text = folder.join(path.file_name().unwrap_or_default()).to_string_lossy().to_lowercase();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!(r"\\.\pipe\skyctl-stack-{hash:016x}")
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: a manual-reset event without a name, owned at once.
    let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if h.is_null() { return Err(io::Error::last_os_error()); }
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

/// Starts one overlapped operation and waits for it: the number of bytes moved.
fn overlapped(handle: HANDLE, start: impl FnOnce(*mut OVERLAPPED) -> i32) -> io::Result<u32> {
    let ev = event()?;
    let mut o: OVERLAPPED = unsafe { std::mem::zeroed() };
    o.hEvent = ev.as_raw_handle();
    if start(&mut o) == 0 {
        let e = io::Error::last_os_error();
        match e.raw_os_error().map(|c| c as u32) {
            Some(ERROR_IO_PENDING) => {}
            Some(ERROR_PIPE_CONNECTED) => return Ok(0),
            _ => return Err(e),
        }
    }
    let mut n = 0u32;
    // SAFETY: `o` and the event live until this returns, and it waits for the operation to end.
    if unsafe { GetOverlappedResult(handle, &o, &mut n, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(n)
}

fn ended(e: &io::Error) -> bool {
    matches!(e.raw_os_error().map(|c| c as u32), Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED))
}

fn create_instance(name: &[u16], first: bool) -> io::Result<OwnedHandle> {
    let flags = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
    // SAFETY: `name` is a terminated string; default security.
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), flags, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, PIPE_BUFFER, PIPE_BUFFER, 0, std::ptr::null()) };
    if h == INVALID_HANDLE_VALUE { return Err(io::Error::last_os_error()); }
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

fn stream(handle: OwnedHandle, server: bool) -> Stream {
    Stream(Arc::new(Pipe { handle, server, write: Mutex::new(()), down: Default::default() }))
}

/// Where the stacker connects. One instance of the pipe is always waiting.
pub struct Listener {
    name: Vec<u16>,
    next: Mutex<Option<OwnedHandle>>,
}

impl Listener {
    /// Listens for `path`'s pipe; fails if another program already does.
    pub fn bind(path: &Path) -> io::Result<Listener> {
        let name = wide(&pipe_name(path));
        let first = create_instance(&name, true)?;
        Ok(Listener { name, next: Mutex::new(Some(first)) })
    }

    pub fn accept(&self) -> io::Result<Stream> {
        let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
        let pipe = match next.take() {
            Some(p) => p,
            None => create_instance(&self.name, false)?,
        };
        let h = pipe.as_raw_handle();
        // SAFETY: an instance of ours that nothing is connected to yet.
        overlapped(h, |o| unsafe { ConnectNamedPipe(h, o) })?;
        *next = create_instance(&self.name, false).ok();
        Ok(stream(pipe, true))
    }
}

/// Connects to the recorder listening for `path`.
pub fn connect(path: &Path) -> io::Result<Stream> {
    let name = wide(&pipe_name(path));
    // SAFETY: a terminated name; the server may learn who we are but not act as us.
    let h = unsafe { CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, std::ptr::null_mut()) };
    if h == INVALID_HANDLE_VALUE { return Err(io::Error::last_os_error()); }
    Ok(stream(unsafe { OwnedHandle::from_raw_handle(h) }, false))
}

/// Ends the connection for every clone of the stream: a blocked `recv` returns. The listening side can end it for the other one too;
/// the connecting side's end is seen when its last clone is dropped.
pub fn shutdown(sock: &Stream) {
    sock.0.down.store(true, std::sync::atomic::Ordering::SeqCst);
    let h = sock.0.handle.as_raw_handle();
    // SAFETY: our own handle.
    unsafe {
        if sock.0.server { DisconnectNamedPipe(h); }
        CancelIoEx(h, std::ptr::null());
    }
}

/// A duplicate of `handle` in the process at the other end: the number it has there, and that process (to take it back).
fn give(sock: &Stream, handle: RawRingHandle) -> io::Result<(u64, OwnedHandle)> {
    let pipe = sock.0.handle.as_raw_handle();
    let mut pid = 0u32;
    // SAFETY: a connected pipe of ours.
    let ok = unsafe { if sock.0.server { GetNamedPipeClientProcessId(pipe, &mut pid) } else { GetNamedPipeServerProcessId(pipe, &mut pid) } };
    if ok == 0 { return Err(io::Error::last_os_error()); }
    let p = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) };
    if p.is_null() { return Err(io::Error::last_os_error()); }
    let process = unsafe { OwnedHandle::from_raw_handle(p) };
    let mut there: HANDLE = std::ptr::null_mut();
    // SAFETY: `handle` is valid for this call and the process handle allows duplication.
    if unsafe { DuplicateHandle(GetCurrentProcess(), handle, process.as_raw_handle(), &mut there, 0, 0, DUPLICATE_SAME_ACCESS) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((there as usize as u64, process))
}

fn write_all(sock: &Stream, mut buf: &[u8]) -> io::Result<()> {
    let h = sock.0.handle.as_raw_handle();
    while !buf.is_empty() {
        let len = buf.len().min(PIPE_BUFFER as usize) as u32;
        // SAFETY: `buf` outlives the operation, which `overlapped` waits for.
        let n = overlapped(h, |o| unsafe { WriteFile(h, buf.as_ptr(), len, std::ptr::null_mut(), o) })?;
        buf = &buf[n as usize..];
    }
    Ok(())
}

/// Sends one message (4-byte little-endian length, then the bytes), with the ring's handle given to the other side if there is one.
pub fn send(sock: &Stream, body: &[u8], fd: Option<RawRingHandle>) -> io::Result<()> {
    let _one = sock.0.write.lock().unwrap_or_else(|e| e.into_inner());
    if sock.0.down.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the connection was shut down"));
    }
    let given = match fd {
        Some(h) => Some(give(sock, h)?),
        None => None,
    };
    let mut buf = Vec::with_capacity(body.len() + 12);
    buf.extend_from_slice(&(body.len() as u32 | if given.is_some() { HAS_HANDLE } else { 0 }).to_le_bytes());
    if let Some((there, _)) = &given { buf.extend_from_slice(&there.to_le_bytes()); }
    buf.extend_from_slice(body);
    let r = write_all(sock, &buf);
    if let (Err(_), Some((there, process))) = (&r, &given) {
        // the other side will never hear of its duplicate: close it there
        let mut here: HANDLE = std::ptr::null_mut();
        unsafe {
            if DuplicateHandle(process.as_raw_handle(), *there as usize as HANDLE, GetCurrentProcess(), &mut here, 0, 0, DUPLICATE_CLOSE_SOURCE) != 0 {
                CloseHandle(here);
            }
        }
    }
    r
}

/// Reads messages from the pipe, collecting the handles that come with them.
pub struct Receiver {
    sock: Stream,
    buf: Vec<u8>,
    fds: std::collections::VecDeque<OwnedHandle>,
}

impl Receiver {
    pub fn new(sock: Stream) -> Receiver { Receiver { sock, buf: Vec::new(), fds: Default::default() } }

    /// Blocks until a whole message is there. `Ok(None)` when the other side closed the connection.
    pub fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        loop {
            if self.buf.len() >= 4 {
                let word = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
                let (len, extra) = ((word & !HAS_HANDLE) as usize, if word & HAS_HANDLE != 0 { 8 } else { 0 });
                if len > MAX_MESSAGE {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
                }
                if self.buf.len() >= 4 + extra + len {
                    if extra == 8 {
                        let there = u64::from_le_bytes(self.buf[4..12].try_into().unwrap_or_default());
                        // SAFETY: a handle the other side made for this process and nothing else holds.
                        self.fds.push_back(unsafe { OwnedHandle::from_raw_handle(there as usize as RawHandle) });
                    }
                    let msg = self.buf[4 + extra..4 + extra + len].to_vec();
                    self.buf.drain(..4 + extra + len);
                    return Ok(Some(msg));
                }
            }
            if self.sock.0.down.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(None);
            }
            let mut tmp = [0u8; 8192];
            let h = self.sock.0.handle.as_raw_handle();
            // SAFETY: `tmp` outlives the operation, which `overlapped` waits for.
            match overlapped(h, |o| unsafe { ReadFile(h, tmp.as_mut_ptr(), tmp.len() as u32, std::ptr::null_mut(), o) }) {
                Ok(0) => return Ok(None),
                Ok(n) => self.buf.extend_from_slice(&tmp[..n as usize]),
                Err(e) if ended(&e) || self.sock.0.down.load(std::sync::atomic::Ordering::SeqCst) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
    }

    /// The oldest handle received and not yet taken.
    pub fn take_fd(&mut self) -> Option<OwnedHandle> { self.fds.pop_front() }
}

/// A convenience for senders that hold the stream behind a lock: writes a whole message.
pub fn send_text(sock: &Stream, text: &str, fd: Option<RawRingHandle>) -> io::Result<()> { send(sock, text.as_bytes(), fd) }

#[cfg(test)]
#[path = "ipc_tests.rs"]
mod tests;
