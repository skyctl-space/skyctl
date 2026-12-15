# 0094. A box has a name and a first-run setup kept on the box

- Status: Proposed (nothing is built; the code comes with the setup track, slice 1)
- Date: 2026-12-15
- Refines: [0054](0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md) (the `box_id`), [0056](0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) (Settings > Box), [0057](0057-the-box-never-depends-on-a-connected-client.md) (no client is guaranteed to be there)
- Research: `docs/project/first-run-and-pairing-ux-2026-12-14.md`, `docs/project/setup-track-plan-2026-12-15.md`

## Context

A new SkyCtl box opens on the Camera tab with nothing said about what it is, what it images or where it stands. A person with two boxes cannot
tell them apart, and the box has an id (`box_id`, ADR 0054) that no human reads. A first-run wizard is wanted, but the box may be reached by
several phones, and a phone that closes the page must not lose the setup: where the setup stands belongs to the box, not to a browser.

## Decision

1. **The settings file gets one key, `box`**: `{name, mode, setup: {step, done_at}}`. `box_id` stays where it is (written by the engine at start,
   public by design, never a serial number or a MAC). A new module `boxinfo.rs` owns `box`; the engine is not touched.
2. **The name** is 1 to 40 characters, shown everywhere (page title, header, Settings > Box, the discovery announcement). Its default is the host
   name, or `skyctl-<4 characters of box_id>` when the host name is `raspberrypi`. Renaming the box never renames the host name by itself
   (ADR 0101 says how the two meet).
3. **`setup.step`** is one of `name`, `mode`, `location`, `password`, `phone`, `done`, in this order. Slice 1 uses `name`, `mode`, `location` and
   `done`; `password` and `phone` are reserved here for the security slice and are skipped (the state goes from `location` to `done`) until it
   exists. The step is the next one to show, written by the server when a step is finished or skipped; a browser that reloads, or a second phone,
   resumes at the same step.
4. **Everything is skippable.** `Not now` leaves the step where it is and the screen lands on the Camera tab; a quiet `Finish setup` row stays in
   Settings > Box. A skipped location leaves the site unset, exactly as today. There are no setup chips and no nagging (the owner's decision of
   2026-12-14); the one standing reminder, when it comes, is the security one of the later slice.
5. **An existing box counts as done and never sees the wizard.** At start, a settings file that has any key besides `box_id` and no `box` key is
   an existing box: `setup.step = done`, `name` = the host name, `mode = solar`. An empty or missing file is a new box at `name`. The browser
   tests' configuration is seeded with `done`.
6. **One writer: the server.** The page asks (`PUT /api/box`), the server validates and writes, and the status (`status.box`, `status.setup`)
   carries the result to every client. The page keeps no copy of the step, and no endpoint lets a client skip to a step whose input is missing.
7. **`GET /api/hello`** answers `{box_id, name, version, api, mode, setup, auth, ports}` with no secret, so a page or a phone can ask who is
   there before it knows anything else. It carries no site, no serial number, no address list.

## Alternatives considered

- The step in the browser's local storage. A second phone, or a cleared browser, would run the wizard again on a box that was set up.
- A first-run flag file next to the settings. The settings file already is the one place the box writes its own choices, and the migration rule
  needs to read it.
- A wizard that cannot be left. A person with a clear sky and a Sun to catch must be able to skip all of it.

## Consequences

An existing box is untouched on upgrade. A box restored from a card image keeps its name and its step. The status gets two small keys, added
on the HTTP side, so the status golden changes in the same pull request. A box that is open on the network (no password yet) lets any client
change the name; that is the open box's general cost, taken up by the security slice.
