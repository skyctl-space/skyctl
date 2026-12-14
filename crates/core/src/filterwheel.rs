//! Filter wheel abstraction (a motorised wheel of filters in front of the camera: the ToupTek EFW).
//!
//! Slots are counted from 0 here and in the API; the screen shows them from 1, as the wheels are labelled. Like the other devices, a driver
//! is blocking and is called from the engine thread only.

use crate::Result;
use serde::Serialize;

/// A filter wheel a driver found.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct FilterWheelInfo {
    pub driver: String,
    pub id: String,
    pub name: String,
}

pub trait FilterWheel: Send {
    /// The model ("ToupTek EFW"): what it is called on the screen and in the logs.
    fn name(&self) -> String;
    /// What tells THIS wheel from another one and stays the same when it is unplugged, plugged into another port or its USB index changes (the
    /// serial number the maker put in it); `None` when the wheel has none. The filter names the owner chose are kept under it. A wheel
    /// without one falls back to the key `driver/name` (`engine/wheel.rs`, ADR 0044).
    fn identity(&self) -> Option<String> { None }
    /// How many slots it has.
    fn slots(&self) -> u32;
    /// The slot counts the wheel can be told it has (a ToupTek EFW is sold with 5, 7 or 8); empty when it knows by itself.
    fn slot_choices(&self) -> Vec<u32> { Vec::new() }
    /// Tells the wheel how many slots it has (one of `slot_choices`).
    fn set_slots(&mut self, _n: u32) -> Result<()> { Err(crate::Error::Unsupported("setting the slot count on this wheel".into())) }
    /// How long a turn may take before the app calls the wheel stuck (it never said it arrived): 15 s by default; a wheel that is slower says so (QHY recommends 25 s).
    fn move_limit(&self) -> std::time::Duration { std::time::Duration::from_secs(15) }
    /// The slot in the light path, from 0; `None` while the wheel turns.
    fn position(&mut self) -> Result<Option<u32>>;
    /// Starts a turn to `slot` (from 0) and returns at once: `position()` says when it is there.
    fn move_to(&mut self, slot: u32) -> Result<()>;
}

pub trait FilterWheelDriver: Send + Sync {
    fn name(&self) -> &'static str;
    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>>;
    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>>;
}
