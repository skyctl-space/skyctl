# 0074. Park and Home are separate, and the box parks a mount that has no park

- Status: Accepted (built, issue #718; simulators only)
- Date: 2026-12-17

## Context

Home is a mount's zero position. Park is a resting position chosen for the site: the mount stops there, does not track and refuses moves until it is unparked ([#718](https://github.com/skyctl-space/skyctl/issues/718)). ADR 0007 left park out. Some mounts have a park of their own (ZWO's protocol V2.1: `:hP#`, `:Sp01#`, `:Spu#`, `:Gps#`), others have none or none that the driver uses. The end of an unattended night needs one command that works on all of them.

## Decision

- Three actions, each needing `confirm`: park, unpark, set park position. `Mount` has `native_park`, `park`, `unpark`, `set_park_position`, with no park as the default.
- **A mount with its own park** (ZWO AM3 and AM5) is told to use it. As INDIGO's driver does, the mount is sent Home first and then `:hP#`. Setting the position stores where it points (`:Sp01#`).
- **Every other mount is parked by the box** (the owner's decision, 2026-12-17): a Go to the hour angle and declination it keeps, then tracking off; the box remembers "parked", across a restart, and refuses moves. Addendum (issue #600): on a mount without absolute encoders, a lost link forgets this memory, since the mount may have been switched on somewhere else.
- The box records the position (hour angle, declination) whenever it is set, for both kinds, and judges it before anything moves as a Go to's target is judged: the optical setup's forbidden positions (#430) and the Sun guard (no override). A mount's own park never set from SkyCtl has an unknown position: allowed only when the setup has no limits.
- The horizon rule of a Go to is not applied: a park position may be low on purpose, and the telescope was there when it was set.
- STOP gives up a park. A park that does not finish is reported and the mount is not called parked.
- Unpark moves nothing and leaves tracking off.
- A park is refused while a capture runs. The sequencer's end actions are these same commands, in order: end the capture, park (or Send home), wait for `status.mount.park` to be `parked`, then warm up or switch the cooler off.

## Alternatives considered

- Use Home as park: a roof or a cover needs another position, and Home does not refuse moves.
- The box parks every mount, ZWO too: a ZWO mount would not know it is parked, so its hand controller or app could move it.
- Park with the box's Go to where the mount's own commands are unproven: the ZWO commands are in the maker's document and used by INDIGO; they are on the hardware checklist instead.

## Consequences

The straight-line path check of #430 is a model; a mount's own park, and the Home move before it, choose their own path. A box park restores where the telescope points, not which side of the pier it is on, and depends on the mount's pointing being right. A box-parked mount moved by its hand controller still reads as parked until it is unparked. None of this has run on a real mount.
