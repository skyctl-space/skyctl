//! What the link between the recorder and the stacker must do, whatever carries it (a Unix socket or a Windows named pipe).

use super::*;
use crate::{Geometry, Ring};

/// A listener and a connected pair: (the listening side, the connecting side).
fn pair(name: &str) -> (std::path::PathBuf, Stream, Stream) {
    let dir = std::env::temp_dir().join(format!("skyctl-ipc-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("stack.sock");
    let listener = Listener::bind(&path).unwrap();
    let p = path.clone();
    let client = std::thread::spawn(move || connect(&p).unwrap());
    let server = listener.accept().unwrap();
    (dir, server, client.join().unwrap())
}

#[test]
fn a_ring_travels_to_another_mapping_with_its_messages_in_order() {
    let g = Geometry { width: 16, height: 8, bits: 16, format: 0 };
    let (ring, fd) = Ring::create(g, 4).unwrap();
    let (dir, a, b) = pair("ring");
    send(&a, b"hello", None).unwrap();
    send(&a, b"ring", Some(raw(&fd))).unwrap();
    send(&a, &vec![7u8; 5_000], None).unwrap();
    let mut rx = Receiver::new(b);
    assert_eq!(rx.recv().unwrap().unwrap(), b"hello");
    // (a descriptor may already have been received along with the bytes that follow: what matters is that it is there by the time
    // its own message has been read)
    assert_eq!(rx.recv().unwrap().unwrap(), b"ring");
    let got = rx.take_fd().expect("the descriptor arrived with its message");
    assert_eq!(rx.recv().unwrap().unwrap().len(), 5_000);
    // the other side maps the same memory
    let other = Ring::from_handle(&got).unwrap();
    let mut p = ring.become_producer();
    p.push(&vec![9u8; ring.frame_bytes()], Default::default()).unwrap();
    assert_eq!(other.newest(), 1);
    // and keeps it when the first owner has let go
    drop((p, ring, fd));
    assert_eq!(other.newest(), 1);
    drop(a);
    assert!(rx.recv().unwrap().is_none(), "a closed connection reads as the end");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_send_goes_through_while_the_same_connection_is_waiting_to_receive() {
    let (dir, server, client) = pair("duplex");
    let reading = server.try_clone().unwrap();
    let reader = std::thread::spawn(move || Receiver::new(reading).recv().unwrap());
    std::thread::sleep(std::time::Duration::from_millis(50)); // the read is blocked by now
    send(&server, b"from the listening side", None).unwrap();
    let mut rx = Receiver::new(client.try_clone().unwrap());
    assert_eq!(rx.recv().unwrap().unwrap(), b"from the listening side");
    send(&client, b"and back", None).unwrap();
    assert_eq!(reader.join().unwrap().unwrap(), b"and back");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shutting_a_connection_down_ends_both_sides() {
    let (dir, server, client) = pair("shutdown");
    let reading = server.try_clone().unwrap();
    let reader = std::thread::spawn(move || Receiver::new(reading).recv());
    std::thread::sleep(std::time::Duration::from_millis(50));
    shutdown(&server);
    assert!(!matches!(reader.join().unwrap(), Ok(Some(_))), "the blocked read returned");
    assert!(!matches!(Receiver::new(client).recv(), Ok(Some(_))), "the other side sees the end");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_listening_is_an_error_and_a_message_too_large_is_refused() {
    let dir = std::env::temp_dir().join(format!("skyctl-ipc-{}-none", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(connect(&dir.join("stack.sock")).is_err());
    let (dir2, a, b) = pair("large");
    let t = std::thread::spawn(move || Receiver::new(b).recv());
    let _ = send(&a, &vec![0u8; MAX_MESSAGE + 1], None); // may fail to send once the other side gives up
    drop(a);
    assert!(t.join().unwrap().is_err());
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}
