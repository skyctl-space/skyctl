//! The filter wheel on a QHY camera's own CFW port (QHYCFW2, QHYCFW3 on the 4-pin cable, the internal wheels of some models), ADR 0055, stage B. **Never run on a real
//! wheel.** Written from QHY's filter-wheel API page and INDI's behaviour (knowledge only).
//!
//! The wheel exists only while its camera is open: it is driven through the camera's handle (`IsQHYCCDCFWPlugged`, `CONTROL_CFWSLOTSNUM`, `SendOrder2QHYCCDCFW`,
//! `GetQHYCCDCFWStatus`). So the camera registers a [`CamLink`] when it opens (`LINKS`), the wheel driver lists a wheel for every open camera that reports one and opens
//! it by taking a clone of the link, and the `FilterWheel` trait stays as it is (option A of the research). A wheel call checks the link's `alive` flag under the
//! library's lock, and a closing camera clears it before the handle is closed: the engine's ordinary "the wheel stopped answering" path then runs.
//!
//! Assumptions, to be checked on a real wheel (hardware checklist): the position characters are the hex digits of the slot (`0` to `9`, `A` to `F`; the same for
//! 1 to 9 slots as `'0' + slot`); the status call answers the CURRENT position until the wheel arrives; a slot count above 16 means no wheel (read again after 500 ms,
//! as INDI does); a count of 9 is also what the SDK answers for a camera that does not know, so the screen lets the user correct the count (5, 7 or 9).

use super::*;
use rustflare_core::{FilterWheel, FilterWheelDriver, FilterWheelInfo};

/// QHY recommends a 25 s limit for a turn; the engine reports a wheel stuck only after this.
const MOVE_LIMIT: Duration = Duration::from_secs(30);
/// How often the status is asked while the wheel turns (QHY recommends every 500 ms; the engine asks every 250 ms).
const POLL_EVERY: Duration = Duration::from_millis(500);
/// A wheel that was not found is looked for again at most this often when the wheels are listed.
const REPROBE_EVERY: Duration = Duration::from_secs(5);
/// The slot counts a user may choose when the SDK's answer (9) cannot be trusted.
const SLOT_CHOICES: [u32; 3] = [5, 7, 9];
const MAX_SLOTS: u32 = 16;

/// The character the SDK takes and gives for a slot (from 0): its hex digit.
pub(crate) fn slot_char(slot: u32) -> char {
    char::from_digit(slot.min(15), 16).map(|c| c.to_ascii_uppercase()).unwrap_or('0')
}

/// The slot a position character stands for.
pub(crate) fn char_slot(c: char) -> Option<u32> {
    c.to_digit(16)
}

/// Looks for a wheel on the camera's CFW port: no port, no wheel, no waiting. With a port: `IsQHYCCDCFWPlugged` up to `tries` times 200 ms apart (INDI's retries: it sometimes
/// misses a wheel), then the slot count, read again after 500 ms when it is above 16 (then it means none).
pub(super) fn detect(link: &CamLink, tries: u32) {
    let a = &link.api;
    let found = (|| {
        if !a.avail(link.h, ctl::CFWPORT) {
            return None;
        }
        let plugged = a.cfw_plugged?;
        let mut ok = false;
        for i in 0..tries.max(1) {
            let there = link.alive.load(Ordering::SeqCst) && {
                let _g = a.g();
                // SAFETY: handle of an open camera (`alive`, under the library's lock).
                let rc = unsafe { plugged(link.h as Handle) };
                rc == OK
            };
            if there {
                ok = true;
                break;
            }
            if i + 1 < tries {
                std::thread::sleep(hook_ms("RUSTFLARE_QHY_CFW_RETRY_MS", 200));
            }
        }
        if !ok {
            return None;
        }
        let read = || a.get(link.h, ctl::CFWSLOTSNUM);
        let mut n = read();
        if !(1.0..=MAX_SLOTS as f64).contains(&n) {
            std::thread::sleep(hook_ms("RUSTFLARE_QHY_CFW_REREAD_MS", 500));
            n = read();
        }
        (1.0..=MAX_SLOTS as f64).contains(&n).then_some(n as u32)
    })();
    let mut info = lock(&link.cfw);
    match found {
        Some(n) => {
            *info = CfwInfo { slots: Some(n), ambiguous: n == 9, probed: None };
            log::info!(
                "QHY {}: a filter wheel on the camera's port, {n} slots{}",
                link.model,
                if n == 9 { " (9 is also the SDK's answer for a camera that does not know: the screen lets you set 5, 7 or 9)" } else { "" }
            );
        }
        None => *info = CfwInfo { slots: None, ambiguous: false, probed: Some(Instant::now()) },
    }
}

/// Lists and opens the wheels on the CFW ports of the open QHY cameras. With no QHY camera open it lists nothing and never touches the library.
pub struct QhyWheelDriver;

impl FilterWheelDriver for QhyWheelDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>> {
        let links: Vec<Arc<CamLink>> = lock(&LINKS).iter().filter(|l| l.alive.load(Ordering::SeqCst)).cloned().collect();
        let mut out = vec![];
        for l in links {
            // a wheel plugged in or switched on after the camera opened: one more look, not more often than every few seconds
            let again = { let i = lock(&l.cfw); i.slots.is_none() && i.probed.map_or(true, |t| t.elapsed() >= REPROBE_EVERY) };
            if again {
                detect(&l, 1);
            }
            let info = *lock(&l.cfw);
            if let Some(n) = info.slots {
                out.push(FilterWheelInfo { driver: DRIVER.into(), id: l.id.clone(), name: format!("{} ({n} slots) on {}", wheel_label(), l.model) });
            }
        }
        Ok(out)
    }

    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>> {
        let link = lock(&LINKS).iter().find(|l| l.id == id && l.alive.load(Ordering::SeqCst)).cloned();
        let link = link.ok_or_else(|| Error::NotFound(format!("the QHY camera {id}, which this filter wheel hangs from, is not open: open the camera first")))?;
        let info = *lock(&link.cfw);
        let slots = info.slots.ok_or_else(|| Error::NotFound(format!("no filter wheel on the port of the QHY camera {id}")))?;
        Ok(Box::new(QhyWheel { link, slots, ambiguous: info.ambiguous, target: None, last: None, last_poll: None }))
    }
}

fn wheel_label() -> &'static str { "QHY filter wheel" }

pub(crate) struct QhyWheel {
    link: Arc<CamLink>,
    slots: u32,
    ambiguous: bool,
    /// The slot it was told to go to, until the status says it is there.
    target: Option<u32>,
    /// What the last status read answered.
    last: Option<u32>,
    last_poll: Option<Instant>,
}

impl QhyWheel {
    fn gone(&self) -> Error {
        Error::Camera(format!("the QHY camera {} was closed or lost, and the filter wheel on its port with it", self.link.id))
    }
}

impl FilterWheel for QhyWheel {
    fn name(&self) -> String { format!("{} ({} slots)", wheel_label(), self.slots) }

    /// The wheel has no serial number of its own: it is told apart by the camera it hangs from.
    fn identity(&self) -> Option<String> {
        let id = &self.link.id;
        let serial = id.strip_prefix(self.link.model.as_str()).map(|s| s.trim_start_matches('-')).filter(|s| !s.is_empty()).unwrap_or(id.as_str());
        Some(format!("qhy-cfw-{serial}"))
    }

    fn slots(&self) -> u32 { self.slots }

    fn slot_choices(&self) -> Vec<u32> {
        if self.ambiguous { SLOT_CHOICES.to_vec() } else { Vec::new() }
    }

    fn set_slots(&mut self, n: u32) -> Result<()> {
        if !self.slot_choices().contains(&n) {
            return Err(Error::Unsupported("setting the slot count on this wheel".into()));
        }
        self.slots = n;
        Ok(())
    }

    fn move_limit(&self) -> Duration { MOVE_LIMIT }

    /// One status character: the slot it is at. While a turn is under way the character stays the old one (QHY: arrival is current == target), so the answer is `None`
    /// until it equals the target. Asked at most every 500 ms while turning.
    fn position(&mut self) -> Result<Option<u32>> {
        if !self.link.alive.load(Ordering::SeqCst) {
            return Err(self.gone());
        }
        if self.target.is_some() && self.last_poll.is_some_and(|t| t.elapsed() < POLL_EVERY) {
            return Ok(None);
        }
        let (a, h) = (&self.link.api, self.link.h);
        let f = a.cfw_status.ok_or_else(|| Error::Unsupported("the filter wheel status in this libqhyccd".into()))?;
        let mut buf = [0 as c_char; 64];
        let rc = {
            let _g = a.g();
            if !self.link.alive.load(Ordering::SeqCst) {
                return Err(self.gone());
            }
            // SAFETY: handle of an open camera (checked under the library's lock); the buffer is far larger than the one character the SDK writes.
            unsafe { f(h as Handle, buf.as_mut_ptr()) }
        };
        self.last_poll = Some(Instant::now());
        if rc != OK {
            return Err(Error::Camera(format!("QHY filter wheel status failed ({rc:#x})")));
        }
        self.last = (buf[0] != 0).then(|| char_slot(buf[0] as u8 as char)).flatten().filter(|s| *s < self.slots);
        match (self.target, self.last) {
            (Some(t), Some(at)) if at == t => {
                self.target = None;
                Ok(Some(at))
            }
            (Some(_), _) => Ok(None),
            // nothing asked: where it is, or `None` for a character that is no slot (the wheel is turning by itself, or is resetting)
            (None, at) => Ok(at),
        }
    }

    /// `SendOrder2QHYCCDCFW` with the slot's character; returns at once (the status says when it is there).
    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("this wheel has {} slots (0 to {}), not a slot {slot}", self.slots, self.slots - 1)));
        }
        if !self.link.alive.load(Ordering::SeqCst) {
            return Err(self.gone());
        }
        let (a, h) = (&self.link.api, self.link.h);
        let f = a.cfw_send.ok_or_else(|| Error::Unsupported("moving the filter wheel in this libqhyccd".into()))?;
        let mut order = [slot_char(slot) as u8 as c_char, 0];
        let rc = {
            let _g = a.g();
            if !self.link.alive.load(Ordering::SeqCst) {
                return Err(self.gone());
            }
            // SAFETY: handle of an open camera (checked under the lock); the SDK reads one character.
            unsafe { f(h as Handle, order.as_mut_ptr(), 1) }
        };
        if rc != OK {
            return Err(Error::Camera(format!("QHY filter wheel move to slot {slot} failed ({rc:#x})")));
        }
        self.target = Some(slot);
        self.last_poll = Some(Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_is_a_hex_character_and_back() {
        assert_eq!((0..16).map(slot_char).collect::<String>(), "0123456789ABCDEF");
        for s in 0..16 {
            assert_eq!(char_slot(slot_char(s)), Some(s));
        }
        assert_eq!(char_slot('g'), None);
        assert_eq!(char_slot('-'), None);
        // up to 9 slots the character is '0' + slot, which is what QHY's page says
        assert!((0..9).all(|s| slot_char(s) as u32 == '0' as u32 + s));
    }
}
