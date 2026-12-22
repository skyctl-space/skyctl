# 0038. ToupTek cameras and a filter wheel device

- Status: Accepted (built; tried on one ToupTek 290M and one EFW, 2026-12-10)
- Date: 2026-12-09

## Context

A tester owns a ToupTek 290M camera (IMX290 mono) and a ToupTek EFW filter wheel. Both are driven by the same vendor
library, `libtoupcam`, which the INDI third-party drivers package for Debian and Ubuntu (`libtoupcam`, with its udev rule). RustFlare had no
filter wheel at all.

## Decision

- **Cameras:** a `toupcam` driver in `rustflare-camera`, behind the `toupcam` feature, loading `libtoupcam` at run time like the ZWO driver
  (ADR 0014): never linked or bundled, a missing library lists nothing. RAW mode, video (trigger 0) mode, pull mode with the SDK's event
  callback; 16-bit frames are shifted from the sensor's depth to the full 16-bit range, as the ZWO SDK delivers them. Devices flagged as filter
  wheels are left out of the camera list.
- **Filter wheels:** a new `FilterWheel` / `FilterWheelDriver` trait in `rustflare-core` (slots from 0, `position()` is `None` while turning,
  `move_to` returns at once), a `rustflare-filterwheel` crate with a simulator, and the ToupTek EFW in the camera crate's `toupcam` module (same
  library, same loaded instance) registered by the wheel crate when its `toupcam` feature is on. The engine owns the wheel like the focuser:
  remembered for reconnection, polled, dropped with a notice when it stops answering, and it never turns while a recording runs. Filter names and
  a chosen slot count are saved under `filter_wheel` in the settings file. A recording's FITS files carry `FILTER`.

## Alternatives considered

- A separate `rustflare-toupcam` crate for both: one more crate for one library; the camera crate already holds the vendor-library pattern.
- Driving the EFW over INDI: RustFlare talks to devices directly everywhere else.

## Consequences

- The `.deb` can build with `--features toupcam` and needs no new dependency: the library was a Recommends-style optional install; since 2026-12-14 it ships in the package ([ADR 0043](0043-bundle-zwo-sdk-libraries.md), addendum for ToupTek).
- Not yet run on real hardware: the 16-bit shift, the black level range, the EFW reset on connect (copied from INDI) and the slot memory
  (`OPTION_EEPROMCFG`) are the first things to check (hardware checklist).
- Tried on 2026-12-10 on a 290M and a 5-slot EFW ([device trial](../project/2026-12-10-device-trial.md)): streaming, the controls, a SER
  recording, the wheel's turns and FITS `FILTER` are right. Still to do: the camera's name (libtoupcam's model code), binning, and the wheel's
  shorter-way option.
