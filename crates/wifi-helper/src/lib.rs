//! `skyctl-wifi-helper`: the root helper that changes the box's Wi-Fi (ADR 0081, docs/project/wifi-hotspot-and-client.md).
//!
//! Started by systemd as the template unit `skyctl-wifi@<verb>.service`; the polkit rule of the package lets the app's service account start the
//! app verbs and nothing else. It reads ONE validated request file from a tmpfs folder, applies through NetworkManager keyfiles and `iw`, and keeps the
//! way back (confirm or revert) on the monotonic clock and the boot id. No network, no async, no shell, and no password in any command line.

// On Windows there is no helper (Windows manages the network there): only what the app reads is built.
pub mod error;
pub mod infra;
pub mod keyfile;
pub mod model;
#[cfg(unix)]
#[cfg(unix)]
pub mod ops;
pub mod radio;
#[cfg(unix)]
#[cfg(unix)]
pub mod request;
pub mod state;
pub mod sys;
#[cfg(unix)]
#[cfg(unix)]
pub mod testing;
