# ASIAIR Plus in Settings: Power and Computer (design, 2026-12-29)

**Status: proposal for the owner's review. Nothing here is built.** Mockups only (HTML in `src/`, regenerated with `python3 src/gen.py`, rendered with `cd src && node render.mjs .. *.html`). Every number in the pictures is made up; nothing comes from a real unit. Dashed cyan outline = new or changed; everything else is what SkyCtl shows today.

The owner's request: "On power and computer settings SkyCtl should support the ASIAIR." SkyCtl runs on a ZWO ASIAIR Plus (CM4) through SkyCtl OS on Nightbase (`skyctl-space/nightbase`, box `asiair-plus-cm4`).

## What exists today (and is kept)

- **Settings > Power outputs** ([ADR 0095](../../adr/0095-power-outputs-have-their-own-owner-thread.md), `web/src/boxsettings/powerout/`, `crates/server/src/powerout/`): the four 12 V ports from Nightbase's `box.json`, names, uses, power-on state (Nightbase's `power.toml`), the interlocks (mount/camera port locked during a recording, slew, flip, run, guiding), the `powerout` owner thread. Already reported on the real CM4 box (`status.power_outputs`, `dc1`..`dc4`; some ports `can_dim: false`). The rail's **Power** card switches them during a session. **Unchanged** by this proposal apart from where it sits.
- **Settings > Power and computer** (`PowerSettings.tsx`, `status.power`): a Pi's supply (`vcgencmd get_throttled`, the Pi 5's `EXT5V_V`, the Pi 5's USB current limit), the under-voltage stop, a battery, keep awake. Absent on a machine with nothing to show (a Pi 4). On the CM4 `status.power.pi` is there with `input_v: null`.
- **Storage** already offers the Nightbase data partition as "Internal disk /srv/data" (`devices.rs`, `NIGHTBASE_DATA`).
- **Power off when done** already powers the Pi off through `systemctl poweroff` and a polkit rule the package installs (`engine/power.rs`).

## The proposal

Two sections in the group Place and computer, replacing "Power outputs" and "Power and computer":

| Section | What | On a box without it |
|---|---|---|
| **Power** (`power`) | Supply (the 12 V input, the computer's 5 V, the under-voltage stop; a battery and keep-awake where the machine has them), then **12 V outputs**: today's Power outputs page as it is | The 12 V outputs group is **absent** where the box declares no ports (ADR 0095, as today) |
| **Computer** (`computer`, new) | What the box is; Connections (USB 3, Wi-Fi radio, Bluetooth, Wi-Fi antenna); Temperature; where recordings go (a link to Storage); System (SkyCtl, OS, Nightbase); Restart and Shut down | Always present (it always has something: the model, the versions, Restart). This removes today's "absent where nothing to show" exception for the Pi 4 |

Pictures:

| File | Shows |
|---|---|
| `d1-power-desktop.png` | Power, ASIAIR (left) and Raspberry Pi 5 (right), 1440 x 900 |
| `d2-computer-desktop.png` | Computer, ASIAIR and Pi 5 |
| `d3-states-desktop.png` | ASIAIR during a recording (greyed, with reasons); the Restart confirmation |
| `p1-asiair-phone.png` | ASIAIR at 390: the list, Power, Computer (the sheets shown whole) |
| `p2-pi-phone.png` | Pi 5 at 390: the list, Power, Computer |
| `p3-asiair-states-phone.png` | ASIAIR with the firmware files missing; the Shut down sheet |

### Power on an ASIAIR

- **12 V input: "Not measured"**, said in words, because the box has no sensor for it (`box.json` has none; nothing in OpenAstro's notes either). Not a greyed control: there is nothing to press.
- **Computer's 5 V**: the CM4's own under-voltage flags (`get_throttled`), which do work on a CM4. Worded as the 5 V the box makes from its 12 V, so nobody reads it as the battery.
- The under-voltage stop as today.
- **12 V outputs**: today's page, plus one line: which socket on the case is Port 1 to 4 is not known for this box yet (Nightbase open question 2). It goes once the sockets are known and `box.json` names them.
- **The ports never switch on by themselves**: the page says so ("not SkyCtl starting or stopping, not an update, not a restart"). The only way a port comes on without a tap is the person's own At power-on choice, applied by Nightbase at boot (ADR 0095, unchanged).

### Computer on an ASIAIR

- **Identity**: "ZWO ASIAIR Plus · Raspberry Pi Compute Module 4 · memory · built-in storage", from `box.json` (`name`) and the kernel. While `box.json` says `verified_on_hardware: false`, one info line says the description has not been checked on a real unit.
- **USB 3 ports**: OK, or NOT WORKING when the Renesas controller is there but its firmware is missing (then nothing on the USB 3 ports shows up). The owner reports USB 3 works on the real box with the firmware from the seed; the bad state is for a box installed without it. **Wi-Fi radio**: OK, or NOT WORKING with no firmware (the box cannot scan or make its hotspot: one of the causes of "the scan shows nothing"). Both point to where the files come from (the person's backup, through SkyCtl Imager) and a guide. **Bluetooth**: on/off, read only.
- **Wi-Fi antenna**: Inside the case / External socket, default External (ZWO's own setting, `dtparam=ant2`). With nothing screwed on the socket, Wi-Fi is weak or finds nothing, so this is the place to fix it. "Takes effect after a restart"; when the choice differs from what is running, a warning line with **Restart now**.
- **Temperature**: the processor's temperature and whether it is slowed down (`get_throttled` bits 1-3); "No fan in this box".
- **Recordings**: where they are saved (Internal disk /srv/data, free of total), a link to Storage; nothing to set here.
- **System**: SkyCtl's version, SkyCtl OS's and Nightbase's (from their release files), Debian, kernel, time since start.
- **Restart, Shut down**: each asks first (d3b, p3c) and says what happens to the 12 V ports: they go off while the box restarts (Nightbase drives the lines low from the moment the firmware reads `config.txt`) and come back only as set in At power-on. **Shut down** offers "Switch the 12 V ports off first" (on by default, visible in the sheet, so it is the person's act): whether a port stays on after a CM4 halts is not known (open question 3).

### What is greyed when

| Control | Greyed while | Reason written under it |
|---|---|---|
| Restart, Shut down, Restart now | a recording, a run, a flip, a slew (the same `lock_of` the ports use) | "A restart ends the recording. Stop it first." |
| Wi-Fi antenna | never on an ASIAIR (it writes the boot file only, for the next start); on a Raspberry Pi 4/5 always | "A Raspberry Pi 5 has only its built-in antenna." |
| Under-voltage stop | never (as today) | |
| 12 V ports | as today (ADR 0095's interlocks) | as today |
| Everything in Computer | while the Nightbase helper is missing (an older image): read-only facts still show, the actions are greyed | "This system has no box helper: update SkyCtl OS." |

Absent, not greyed: the 12 V outputs group (no ports declared, ADR 0095); the USB current limit (only a Pi 5 has it, as today); the Wi-Fi antenna on a laptop or Windows (no such thing there; on any Raspberry Pi it is shown greyed, because a CM4 on another carrier may have the choice).

## What Nightbase must expose (the contract SkyCtl's server calls)

The web app never gets root. SkyCtl's server (`skyctl` user) reads world-readable files and asks a **fixed set of verbs** of a root helper, the same pattern as the Wi-Fi helper (ADR 0081: one request file, one `systemctl start <unit>@<verb>`, one answer file) or simply a polkit rule for those units. Proposed, as Nightbase's (it never names SkyCtl: any layer can use it):

**Reads (no privilege):**

| Fact | Where (proposed) | Exists today? |
|---|---|---|
| Box, ports, antenna options, radio, data partition | `/usr/share/nightbase/box.json` | yes |
| Nightbase build | `/etc/nightbase/release` (make it key=value or JSON) | yes (format to fix) |
| The layer's build (SkyCtl OS version) | `/etc/nightbase/layer-release` written by the layer tool, or SkyCtl OS's own `/etc/skyctl-os/release` | no |
| Seed firmware: which files were wanted, which installed, whether the probed device bound a driver | `/var/lib/nightbase/seed.json` → add `firmware: [{name, for, installed, device_bound}]` | partly (`seed.json` exists) |
| Antenna: configured (boot file) and running (what the firmware applied at boot) | `nightbase-box antenna --json` → `{configured, running, options}` | no |
| Ports | `nightbase-power status --json`, `/run/nightbase/power/<id>` | yes (SkyCtl already uses the sysfs links) |
| Temperature, throttling | the kernel (`/sys/class/thermal`), `vcgencmd` (SkyCtl already reads it) | yes |

**Actions (root, fixed verbs, no free arguments):**

| Verb | Does | Refuses |
|---|---|---|
| `antenna-internal`, `antenna-external` | rewrites `/boot/firmware/nightbase-user.txt` with exactly one antenna line (atomic, fsync); next boot | a box without `boot_config.options.antenna` |
| `reboot`, `poweroff` | `systemctl reboot` / `poweroff` | nothing; SkyCtl does its own interlock before asking. (Could stay a polkit rule for `org.freedesktop.login1.reboot`/`power-off`, as Power off when done does today) |
| `ports-off` | every port to 0 (`nightbase-power` for each), for "Switch the 12 V ports off first" | nothing; the person asked |
| `firmware-reprobe` (later) | re-runs the seed firmware install and reprobes the `probe` devices | while a USB device of the layer is open? (the caller checks) |

Delivery: units `nightbase-box@<verb>.service` (one-shot, `ExecStart=/usr/sbin/nightbase-box <verb>`) plus a polkit rule letting members of a group (`nightbase-admin`, the layer adds its service user) start exactly those units. No request body is needed for these verbs, so no request file either: the verb is the whole request. SkyCtl's side: a small `boxctl` module beside `powerout` (not the engine), routes `GET /api/computer`, `PUT /api/computer/antenna`, `POST /api/computer/restart`, `POST /api/computer/shutdown` (tags `read`, `settings`, `destructive`, `destructive`), each refused with 409 under `lock_of`.

## Open questions (my recommendation in bold)

1. **Two sections (Power, Computer) or keep three (Power outputs, Power and computer, plus a new Computer)?** **Two**: the supply and the ports are one subject on a box that powers the rig; Computer is always there, which removes the Pi 4 "absent" exception. Cost: the Power outputs section id moves (`#settings/power-outputs` should redirect to `#settings/power`; `moved.ts` already does this kind of thing).
2. **Shut down: switch the 12 V ports off first, on by default?** **Yes, on by default and shown in the sheet**: a dew heater left on after the box stops drains a battery all night; it is still the person's act (they see it and press Shut down). Restart needs no such choice: the lines go low at boot anyway.
3. **Does a CM4 keep a port on after `poweroff`?** Unknown; to measure with the owner's LEDs on the PWM ports in the next round (halt, then look). If the lines drop by themselves, the switch in question 2 can go.
4. **Antenna default External, or detect?** **Keep External** (ZWO's own setting) and make the choice visible; there is no reliable way to detect a missing antenna. When a scan finds nothing on a box with an antenna choice, the Wi-Fi section says "No networks found. This box uses its external socket: check the antenna, or choose Inside the case in Computer" (one line, not drawn here).
5. **The buzzer (GPIO 19): beep when the box has started, like ZWO's?** **Yes, on by default, one short beep when SkyCtl is ready** (useful in the dark, and what ASIAIR owners expect), with a switch in Computer. The buzzer is Nightbase's (a `nightbase-buzzer` with a fixed set of patterns); not drawn here, a separate small proposal.
6. **Show "not checked on a real unit"** while `verified_on_hardware` is false? **Yes**, one info line; it goes away by itself when Nightbase flips the flag.
7. **Firmware reprobe button** in the missing-firmware state? **Not in the first slice**: a restart reprobes, and the guide says how to add the file; add the verb only if people get stuck.
8. **Temperature on the vitals strip or a chip when hot?** **A status-bar message only when throttled during a recording** (existing pattern), nothing new on the picture.

Tested: nothing; mockups only.
