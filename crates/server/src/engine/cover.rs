//! The flat cover in the engine: open it, open or close its cap, switch its light, and keep the screen told. Like the filter wheel, a cover that
//! stops answering is dropped with a notice and the remembered one is tried again every few seconds. Neither the cap nor the light changes while a
//! recording runs (the frames being taken would be spoiled).

use super::*;

pub(super) struct OpenCover {
    pub driver: String,
    pub id: String,
    pub dev: Box<dyn skyctl_core::FlatCover>,
    pub state: skyctl_core::FlatCoverState,
    /// Where the cap was last sent (`true` open), until it is there.
    pub target_open: Option<bool>,
}

impl Engine {
    pub(super) fn cmd_list_flat_covers(&mut self) -> Reply {
        self.warn_shared_adapters();
        let mut list = vec![];
        for d in &self.cover.drivers {
            match d.enumerate() {
                Ok(c) => list.extend(c),
                Err(e) => log::debug!("flat cover driver {}: {e}", d.name()),
            }
        }
        Ok(json!(list))
    }

    pub(super) fn cmd_open_flat_cover(&mut self, driver: String, id: String) -> Reply {
        self.close_cover();
        self.open_cover(&driver, &id)?;
        if driver != "simulator" {
            self.cam.startup.flat_cover = Some((driver, id));
            self.save_startup();
        }
        Ok(json!({}))
    }

    pub(super) fn cmd_close_flat_cover(&mut self) -> Reply {
        self.close_cover();
        self.cam.startup.flat_cover = None; // disconnecting on purpose: do not reconnect it by itself
        self.save_startup();
        Ok(json!({}))
    }

    pub(super) fn cmd_flat_cover_cap(&mut self, open: bool) -> Reply {
        self.require_no_recording("the flat cover does not move")?;
        let c = self.cover.cover.as_mut().ok_or("no flat cover connected")?;
        c.dev.set_cap(open).map_err(s)?;
        c.target_open = Some(open);
        c.state.cap = skyctl_core::CapState::Moving;
        self.event("flat_cover_cap", json!({ "open": open }));
        self.cover.last_poll = self.now() - Duration::from_secs(10);
        self.refresh_cover_status();
        Ok(json!({}))
    }

    pub(super) fn cmd_flat_cover_light(&mut self, on: Option<bool>, brightness: Option<u32>) -> Reply {
        self.require_no_recording("the flat light does not change")?;
        let c = self.cover.cover.as_mut().ok_or("no flat cover connected")?;
        if !c.dev.has_light() {
            return Err(crate::msg::keyed("error.this_flat_cover_has_no_light", &[]));
        }
        if let Some(b) = brightness {
            if b > c.dev.brightness_max() {
                return Err(crate::msg::keyed("error.brightness_0_to_not", &[("brightness_max", c.dev.brightness_max().to_string()), ("b", b.to_string())]));
            }
            c.dev.set_brightness(b).map_err(s)?;
            c.state.brightness = Some(b);
        }
        if let Some(on) = on {
            c.dev.set_light(on).map_err(s)?;
            c.state.light_on = on;
        }
        self.event("flat_cover_light", json!({ "on": on, "brightness": brightness }));
        self.cover.last_poll = self.now() - Duration::from_secs(10);
        self.refresh_cover_status();
        Ok(json!({}))
    }

    pub(super) fn open_cover(&mut self, driver: &str, id: &str) -> Result<(), String> {
        let d = self.cover.drivers.iter().find(|d| d.name() == driver).ok_or_else(|| format!("no flat cover driver {driver}"))?;
        let dev = d.open(id).map_err(s)?;
        self.adopt_cover(driver, id, dev)
    }

    /// Takes a flat cover that was opened (by `open_cover`, or by the search of `port_probe.rs`) as the open one.
    pub(super) fn adopt_cover(&mut self, driver: &str, id: &str, mut dev: Box<dyn skyctl_core::FlatCover>) -> Result<(), String> {
        let state = dev.state().map_err(s)?;
        log::info!("flat cover {driver}/{id} open: {} ({:?}, light {})", dev.name(), state.cap, state.light_on);
        self.event("flat_cover_open", json!({ "driver": driver, "id": id, "name": dev.name(), "cap": state.cap, "light_on": state.light_on }));
        self.cover.cover = Some(OpenCover { driver: driver.into(), id: id.into(), dev, state, target_open: None });
        self.refresh_cover_status();
        Ok(())
    }

    pub(super) fn close_cover(&mut self) {
        self.cover.cover = None;
        self.out.status.flat_cover = None;
    }

    pub(super) fn refresh_cover_status(&mut self) {
        self.out.status.flat_cover = self.cover.cover.as_ref().map(|c| crate::status::FlatCoverStatus {
            driver: c.driver.clone(),
            id: c.id.clone(),
            name: c.dev.name(),
            cap: c.state.cap,
            target_open: c.target_open,
            has_light: c.dev.has_light(),
            light_on: c.state.light_on,
            brightness: c.state.brightness,
            brightness_max: c.dev.brightness_max(),
        });
    }

    /// Reads the cover (twice a second while the cap moves, every five seconds otherwise) and publishes what changed.
    pub(super) fn poll_cover(&mut self) {
        let Some(c) = self.cover.cover.as_mut() else {
            if self.cam.startup.enabled && self.cover.last_try.elapsed() >= Duration::from_secs(5) {
                self.cover.last_try = self.now();
                if let Some((driver, id)) = self.cam.startup.flat_cover.clone() {
                    let opened = if driver == "gemini" { self.reconnect_gemini_cover(&id) } else { self.open_cover(&driver, &id).is_ok() };
                    if opened { self.publish(); }
                }
            }
            return;
        };
        let every = if c.target_open.is_some() { Duration::from_millis(500) } else { Duration::from_secs(5) };
        if self.cover.last_poll.elapsed() < every { return; }
        self.cover.last_poll = Instant::now();
        match c.dev.state() {
            Ok(st) => {
                use skyctl_core::CapState::*;
                let arrived = match (c.target_open, st.cap) {
                    (Some(true), Open) | (Some(false), Closed) | (Some(_), Stuck) => true,
                    _ => false,
                };
                let changed = st != c.state;
                c.state = st;
                let name = c.dev.name();
                if arrived {
                    c.target_open = None;
                    self.event("flat_cover_at", json!({ "cap": st.cap }));
                    if st.cap == Stuck {
                        self.notice_key("error", "notice.the_flat_cover_says_its_cap", &[("name", name.to_string())]);
                    }
                }
                if changed || arrived {
                    self.refresh_cover_status();
                    self.publish();
                }
            }
            Err(e) => {
                let name = c.dev.name();
                self.close_cover();
                self.notice_key("error", "notice.the_flat_cover_stopped_answering_it", &[("name", name.to_string()), ("e", e.to_string())]);
                self.publish();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use skyctl_core::{CapState, FlatCover};

    #[test]
    fn the_simulated_cover_is_listed_and_opens() {
        let d = skyctl_cover::drivers();
        let sim = d.iter().find(|d| d.name() == "simulator").unwrap();
        assert_eq!(sim.enumerate().unwrap()[0].id, "0");
        let mut c: Box<dyn FlatCover> = sim.open("0").unwrap();
        assert_eq!(c.state().unwrap().cap, CapState::Closed);
        c.set_cap(true).unwrap();
        assert_eq!(c.state().unwrap().cap, CapState::Moving);
    }
}
