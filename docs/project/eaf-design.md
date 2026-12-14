# ZWO EAF focuser: what is built, what is known, and how it could fit the screen

Status 2026-11-29: the **backend is built and tried on a real EAF** (no screen for it yet). This note is for deciding where it goes on the
screen without disturbing the rest ([ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md): the page never scrolls, the picture keeps its size,
anything that comes and goes is a chip or an overlay). Issue #31.

## What the hardware does (read on the real EAF, firmware 3.3.8, on the ASI533MC Pro's USB hub)

- It is a **HID device** (USB 03c3:1f10, shown by `lsusb` as "ZWO EFF") that ZWO's library `libEAFFocuser.so` (shipped in the package, ADR 0043) reads through
  `/dev/hidraw*`. Only root can open that node by default, so the package installs a udev rule (`packaging/99-skyctl.rules`) and `postinst`
  triggers it. Without it the focuser is found but `EAFOpen` answers 4 and every later call 9.
- The library needs `libudev` without declaring it: the driver loads `libudev.so.1` first, globally.
- Steps: 0 to 65,000 in hardware; the focuser keeps its own **maximum position** (8,000 here) that the app refuses to pass, plus **backlash**,
  **reverse** and **beep** (it beeps on every move, on by default). It says whether it is being turned by its **hand controller**.
- Speed: about 60 steps in half a second; `EAFMove` returns at once and `EAFIsMoving` says when it is there; `EAFStop` works mid-move.
- A **temperature** (31.9 C on the bench next to a warm camera): the board's, not the air's, so it is useful as a trend for focus drift and not as
  an absolute number.
- It sits on the **camera's USB 2 hub**. Power comes through the same cable: if the camera's USB 3 link resets (#105) when the focuser moves,
  the focuser's own 5 V supply is the thing to try.

## What is built

- `Focuser` and `FocuserDriver` traits in `skyctl-core`; a simulator; the EAF driver (dlopen, feature `eaf`, in the Debian build).
- Engine commands and API: `GET /api/focusers`, `POST /api/focuser/open|close|move|halt`, `PUT /api/focuser/settings`; `status.focuser`
  (name, position, target, moving, hand_control, temperature_c, max_step, hardware_max_step, backlash, reverse, beep).
  `move` takes `{"to": steps}` or `{"by": steps}` (inward is negative; `by` is clamped to 0 and the maximum, `to` beyond the maximum is refused).
- The remembered focuser is opened again by itself (like the camera and mount); one that stops answering raises a notice that stays.
- The sidecar notes of recordings carry the focuser's position and temperature, so a stack can be traced to a focus position.
- Tried on the real one through the app: open, move by 60 and back, halt mid-move, refusal beyond the maximum, return to the start position.

## Where it could go on the screen

The focuser is used while looking at the picture and the **focus score** (the focus assist already gives a live score and a history), so it
belongs near both, and it should cost nothing when there is no focuser.

**A. A focuser block inside the existing Focus assist section (Camera tab).** The section already has the switch, the score and the history.
When a focuser is connected it grows a row: position, **- / +** buttons with a step size (10, 50, 200), a **Go to** box and **Stop**.
No new place to learn; the score and the controls are in one block. Weakness: on a phone the section is below the picture, so you look away from
the picture while pressing.

**B. A focuser overlay on the picture (a HUD widget, like the mount position).** Position, **- / +** and **Stop**, draggable and
minimisable, with the focus score beside it. Best for the hands-on moment: eyes on the picture, thumb on the overlay, the score updating next
to the buttons. Weakness: another overlay on a small screen (the layout is saved per phone and wide, so it can be left off).

**C. Connection and settings in More (a "Focuser" item next to the camera and mount cards).** Find, connect, maximum position, backlash,
reverse, beep, set zero. These are things you set once, so they should not be on the Camera tab.

**Recommendation: C for the setup, A for the controls, B as an optional overlay** (off by default, switched on from the overlay menu). A first
version with only C and A changes nothing for anyone without a focuser, adds one block where focusing already happens, and B can follow once we
have used it at the telescope.

## The owner's unit

USB powered (no separate 12 V supply), connected to the ASI533MC's own USB hub, so its motor draws from the same bus as the camera: relevant to the USB resets of #105 (a camera that loses power takes the focuser with it, and both come back by themselves). Other EAF revisions differ (the oldest need 12 V), so the app does not claim a power source for the unit; it shows what the unit reports: model, firmware, position range, backlash, temperature.

## Next stages

1. **Manual control** (the screen above) with the focus score beside it.
2. **Autofocus**: a sweep that moves in steps, takes a short burst at each, scores it with the existing lucky-burst focus metric (the planet and
   disc scores already exist and are seeing-averaged), fits the V-curve or the peak of the curve, goes back to the best position and says so with
   the curve. Backlash is handled by always approaching from the same side. This is the "seeing-robust autofocus" of #31.
3. **Temperature**: log focus position against temperature over a night, then offer a slope.

## Questions for the owner

1. Is the focuser on the C11 only, or also on the solar telescope? (It decides whether the position is remembered per optical setup.)
2. Is a step a useful unit for you, or should the screen offer a rough size (microns of draw tube) once you tell it the gearing?
3. Beep off by default? (It is on in the factory settings.)
4. Should a move during a recording be refused (it ruins the frames), or allowed with a note?
5. Which of A, B and C do you want first?

## Decisions (owner, 2026-11-29)

- **The position is remembered per optical setup** (stored in the setup, next to its focal length): a button saves the current position for the setup, another goes to it; the app never moves the focuser by itself when a setup is applied, it only says when the position differs from the setup's.
- **Beep** is a setting of the focuser (it beeps on every move by default).
- **A move during a recording is refused**, with the reason written under the controls (ADR 0021's way: greyed, with the reason, never hidden). The engine refuses it too, not only the screen.
- **A new Focus tab** replaces options A, B and C: the existing focus assist (score, history; it works without a focuser, for manual focusing) moves there from the Camera tab, and when a focuser is found a focuser block appears (position against the maximum, - / + with a step size, Go to, Stop, temperature; settings collapsed: maximum, backlash, reverse, beep, set zero). With no focuser: only the manual focus assist and a "No focuser found" line with a Connect button. Autofocus goes into the same tab later.
- **Risk to settle first:** six tabs on a 375 px phone. Short label plus icon; the tests that check that no tab label is clipped (also with wide fonts) must cover six tabs at the small sizes; the fall-back is Focus under More on phones only. The tour steps and the guide that point at the focus section (Camera tab) must be re-pointed, and `docs/guide/` updated.
