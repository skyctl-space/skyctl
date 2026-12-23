# 0087. A Deep sky profile

- Status: Accepted
- Date: 2026-12-22

## Context

ADR 0021 made the use profile (`sun_white`, `sun_ha`, `moon`, `planet`, `other`) the way the screen and the engine say what is imaged. A deep-sky box stayed on the default `sun_ha` after the setup wizard chose the deep-sky mode: the mount Inspector offered "Solar tracking", the Darks and flats advice said to point a diffuser at the Sun, the Monitor showed the Sun's 2 ms video exposure. The profile picker exists only in the solar screen's Camera tab, so a deep-sky user could not change it at all. `other` was in practice the deep-sky profile (the folder is named for the target, the Sun detector does not run) but its words say "Anything else", and a user choosing it loses nothing of the Sun's guard. The usability review of 2026-12-22 (P1-7) found it; the owner decided the same day: add a sixth profile, Deep sky, with its own words and defaults.

## Decision

1. **A sixth profile `deep_sky`** (label "Deep sky"). The server enum, `PROFILES`, `PUT /api/profile`, the settings file, optical setups (`profile` of a setup) and `status.profile` carry it. It behaves in the engine as `other` does today (no Sun detector, no flip target, the folder named for the last named Go to); `other` stays for anything else.
2. **Words and defaults.** Its own label, one-line and long description; the flat advice is for the telescope as it images (a panel, the flat cover, a twilight sky), never "point a diffuser at the Sun"; the tracking rate offered on Aim is Star (sidereal); Plate solve, star size, autofocus on stars and dithering apply; the Sun outline, Prominence view, the planet tracker and the automatic flip are greyed with their reason (ADR 0021, never hidden). Plate solve is shown, as on the Moon, Planet and Other profiles. *Addendum 2026-12-23:* a mount that is not tracking is shown at the Star rate and gets it with the person's tracking switch, until a rate is chosen after the connect; nothing is sent for it on its own.
3. **The Sun safety guard is not part of the profile.** The guard that keeps the mount from pointing the telescope at the Sun (ADR 0070 R3 to R5, the Go to checks, the run's checks) is the same on every profile, `deep_sky` included, and is never relaxed by it. Only wording that assumes the Sun is the target changes.
4. **Where it is chosen.** The picker is reachable from the deep-sky screens: Equipment, the Camera row's Inspector (the same control and route as the solar Camera tab). The solar screen keeps its Imaging row.
5. **The rule on entering the deep-sky workspace: offer, never switch.** SkyCtl cannot tell a default `sun_ha` from one the person chose, and ADR 0021 says nothing switches by itself. So entering Deep sky mode changes no profile; where the box is on a Sun profile, the Camera row says so in one line and offers **Switch to Deep sky** (one tap, no confirmation: nothing moves). A person who stays on a Sun profile is not asked again and nothing is taken away. The API refuses nothing because of the profile. *Addendum 2026-12-22:* the setup wizard is not "entering" the workspace: when the person chooses Deep sky in its mode step, that is their own word on what they image, so a box still on a Sun profile takes the Deep sky profile in the same step (a Moon, Planet or Other profile they chose is left alone, and nothing else switches by itself).
6. **Sentences that pointed at solar places.** On the deep-sky screens the filter wheel sentences name Equipment instead of the Camera tab and the rail beside the picture.

## Consequences

- Existing installs and saved settings are unchanged (`sun_ha` default, `other` still valid). A setup that stored `other` for a deep-sky train keeps it.
- The engine files `crates/server/src/engine.rs`, `engine/sun.rs`, `engine/goto.rs`, `engine/frame.rs` and `engine/cmd_devices.rs` each get a one-token change (`Profile::DeepSky` beside `Profile::Other`); no behaviour of any other profile changes, the goldens do not change. This needed the owner's engine exception (ADR 0068).
- Not done: a one-off migration of boxes that finished the wizard in Deep sky mode (they are offered, not moved); a profile-aware default exposure and gain (the exposure belongs to the plan and to Frame); the cooler advice stays the user's (the cooler is never switched by profile).
- Tested on the simulators only.
