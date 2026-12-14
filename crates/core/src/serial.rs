//! Serial ports that cannot freeze the engine (ADR 0051).
//!
//! `serialport` clears `O_NONBLOCK` after it opens a port, so a `write` that follows a successful `poll` is still a blocking call in the kernel. When
//! a USB serial adapter vanishes in the middle of a command, that call can sleep for good, and with it the engine thread, which owns every device
//! (issue #427). `open` keeps the descriptor non-blocking: a read or a write waits at most the port's timeout (`poll`) and then fails with `TimedOut`
//! or `WouldBlock`, which the drivers turn into their normal "device stopped answering" error.

use std::time::Duration;

/// Opens the port described by `builder` with a non-blocking descriptor. The builder's timeout is the longest a read or a write waits.
pub fn open(builder: serialport::SerialPortBuilder) -> serialport::Result<Box<dyn serialport::SerialPort>> {
    #[cfg(unix)]
    {
        let port = builder.open_native()?;
        set_nonblocking(&port).map_err(|e| serialport::Error::new(serialport::ErrorKind::Io(e.kind()), e.to_string()))?;
        Ok(Box::new(port))
    }
    #[cfg(not(unix))]
    {
        builder.open()
    }
}

/// Opens `path` at `baud` with `timeout` and no other settings (the probes and the simple drivers).
pub fn open_simple(path: &str, baud: u32, timeout: Duration) -> serialport::Result<Box<dyn serialport::SerialPort>> {
    open(serialport::new(path, baud).timeout(timeout))
}

/// Makes the descriptor of an open port non-blocking.
#[cfg(unix)]
pub fn set_nonblocking(port: &serialport::TTYPort) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = port.as_raw_fd();
    // SAFETY: fcntl on a descriptor the port owns for the whole call.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serialport::{SerialPort, TTYPort};
    use std::io::{ErrorKind, Read, Write};
    use std::time::Instant;

    #[test]
    fn a_write_to_a_port_nobody_reads_fails_within_its_timeout_instead_of_blocking() {
        // a pty pair: the master is never read, so the slave's output fills up and a blocking write would sleep for good
        let (master, mut slave) = TTYPort::pair().unwrap();
        slave.set_timeout(Duration::from_millis(200)).unwrap();
        set_nonblocking(&slave).unwrap();
        let started = Instant::now();
        let chunk = [0x55u8; 4096];
        let mut failed = None;
        for _ in 0..4096 {
            if let Err(e) = slave.write_all(&chunk) {
                failed = Some(e);
                break;
            }
        }
        let e = failed.expect("the pty buffer must fill up");
        assert!(matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock), "{e:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        drop(master);
    }

    #[test]
    fn a_read_from_a_silent_port_times_out() {
        let (_master, mut slave) = TTYPort::pair().unwrap();
        slave.set_timeout(Duration::from_millis(100)).unwrap();
        set_nonblocking(&slave).unwrap();
        let started = Instant::now();
        let e = slave.read(&mut [0u8; 1]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
