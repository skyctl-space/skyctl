# Deep-sky UX rules: violations today

Made by `node web/scripts/check-ui-rules.mjs --write` (warn-only; 16 found). Rules: [ui-guidelines.md](ui-guidelines.md), "Deep-sky UX rules".


## Rule 1 verb table (use the word of the verb table)

- `deepsky.centre_why_object`: Choose a target first: use Use as target on an object's card.
- `deepsky.p_framing_numbers_soon`: Optics, RA and Dec, angle, nudge pad, mosaic, draft with undo, Add to plan and Go there now.

## Rule 2 one name (Autofocus / Polar alignment)

- `deepsky.fa_loop`: Run a focus loop
- `deepsky.fa_loop_why_sequence`: A sequence is exposing: pause it to run a focus loop.
- `deepsky.focus_start`: Autofocus on stars
- `deepsky.focus_summary`: Autofocus on stars

## Rule 4 a real place (name a rail destination, an Equipment row or a Settings section)

- `deepsky.guiding.no_camera`: No guide camera. Connect one in Devices.
- `deepsky.guiding.why_optics`: Set the guide optics in Devices first.

## Rule 6 deep-sky words (no Sun, Video/Still or ms in deep sky)

- `polarrun.chk_still_no`: Switch the camera to Still mode first: each picture is one exposure that is then solved.
- `polarrun.chk_still_ok`: The camera is in Still mode.

## Rule 6 only what works (nothing "coming soon" on screen)

- `deepsky.coming_soon`: Coming soon
- `deepsky.devices.offsets_soon`: Coming soon: focus offsets by filter.
- `deepsky.frame.mosaic_later`: Mosaic: later.
- `deepsky.no_camera`: No camera is connected. Connecting one from this screen is coming soon.
- `deepsky.rescue_soon`: Park, Skip and Refocus are coming soon.
- `deepsky.review.stretch_soon`: Coming soon: stretch, histogram and star statistics of a stored frame.
