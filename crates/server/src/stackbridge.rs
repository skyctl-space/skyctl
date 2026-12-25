//! The recorder's end of the link to the stacker (ADR 0019). The recorder listens on `stack.sock` in its settings folder; the stacker
//! (`skyctl-stack watch`) connects, and keeps reconnecting if either side restarts. Over it go the frame ring's file descriptor and
//! the burst jobs; back come the finished stacks. A broken link is reported as an event, never silently dropped: the engine falls back
//! to writing the raw video of every burst that was waiting for a stack.

use skyctl_ring::ipc::{self, Listener, RawRingHandle, Receiver, Stream};
use skyctl_ring::RingHandle;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub enum Event {
    Connected,
    Disconnected,
    /// A `done` message from the stacker.
    Done(Value),
}

struct Shared {
    conn: Mutex<Option<(u64, Stream)>>,
    events: Mutex<Vec<Event>>,
    generation: AtomicU64,
    /// The stacker's process id, from its `hello` (0 until it says), for reading its memory.
    pid: AtomicU32,
}

#[derive(Clone)]
pub struct Bridge {
    shared: Arc<Shared>,
}

impl Bridge {
    /// Starts listening. If the socket cannot be made the bridge simply never connects (the recorder works without a stacker).
    pub fn start(path: &Path) -> Bridge {
        let shared = Arc::new(Shared { conn: Mutex::new(None), events: Mutex::new(Vec::new()), generation: AtomicU64::new(0), pid: AtomicU32::new(0) });
        match Listener::bind(path) {
            Ok(listener) => {
                let sh = shared.clone();
                let _ = std::thread::Builder::new().name("stack-bridge".into()).spawn(move || {
                    loop {
                        let Ok(stream) = listener.accept() else {
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            continue;
                        };
                        let gen = sh.generation.fetch_add(1, Ordering::Relaxed) + 1;
                        let Ok(reader) = stream.try_clone() else { continue };
                        if let Some((_, old)) = sh.conn.lock().unwrap().replace((gen, stream)) {
                            ipc::shutdown(&old);
                        }
                        sh.events.lock().unwrap().push(Event::Connected);
                        let sh2 = sh.clone();
                        let _ = std::thread::Builder::new().name("stack-bridge-rx".into()).spawn(move || {
                            let mut rx = Receiver::new(reader);
                            while let Ok(Some(msg)) = rx.recv() {
                                if let Ok(v) = serde_json::from_slice::<Value>(&msg) {
                                    if v["t"] == "hello" {
                                        sh2.pid.store(v["pid"].as_u64().unwrap_or(0) as u32, Ordering::Relaxed);
                                    }
                                    if v["t"] == "done" {
                                        sh2.events.lock().unwrap().push(Event::Done(v));
                                    }
                                }
                            }
                            let mut c = sh2.conn.lock().unwrap();
                            if c.as_ref().map(|(g, _)| *g) == Some(gen) {
                                *c = None;
                                sh2.pid.store(0, Ordering::Relaxed);
                            }
                            sh2.events.lock().unwrap().push(Event::Disconnected);
                        });
                    }
                });
            }
            Err(e) => log::warn!("stack socket {}: {e}; stacking from memory is unavailable", path.display()),
        }
        Bridge { shared }
    }

    pub fn connected(&self) -> bool { self.shared.conn.lock().unwrap().is_some() }

    fn send(&self, body: &Value, fd: Option<RawRingHandle>) -> bool {
        let c = self.shared.conn.lock().unwrap();
        match c.as_ref() {
            Some((_, s)) => ipc::send_text(s, &body.to_string(), fd).is_ok(),
            None => false,
        }
    }

    pub fn send_ring(&self, ring_no: u64, fd: &RingHandle) -> bool { self.send(&serde_json::json!({ "t": "ring", "ring": ring_no }), Some(ipc::raw(fd))) }
    /// Tells the stacker it may unmap a ring: its recording is over. A ring the stacker still maps keeps its shared memory resident (up to
    /// several GB) after the recorder has let go of it.
    pub fn release_ring(&self, ring_no: u64) -> bool { self.send(&serde_json::json!({ "t": "release", "ring": ring_no }), None) }
    /// The connected stacker's process id.
    pub fn pid(&self) -> Option<u32> { Some(self.shared.pid.load(Ordering::Relaxed)).filter(|p| *p != 0 && self.connected()) }
    /// Asks the stacker to give way for guiding (percent of each work item's time it sleeps; 0 lifts it).
    pub fn send_yield(&self, percent: u32) -> bool { self.send(&serde_json::json!({ "t": "yield", "percent": percent }), None) }
    pub fn send_burst(&self, msg: &Value) -> bool { self.send(msg, None) }

    pub fn drain(&self) -> Vec<Event> { std::mem::take(&mut *self.shared.events.lock().unwrap()) }
}
