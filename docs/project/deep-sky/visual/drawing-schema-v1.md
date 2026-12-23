# Telescope drawing schema `skyctl.drawing/1` and `/2` (approved design, 2026-12-22)

The decision is [ADR 0091](../../../adr/0091-a-user-made-telescope-drawing-is-validated-json-per-optical-setup.md). Built-in drawings: the generic refractor, reflector (SCT, Maksutov) and Newtonian; the RedCat below is a worked example of a user-made drawing, not a built-in.

`/1` is the line drawing. `/2` (added the same day, after the owner asked for a more realistic, recognisable RedCat) keeps every field of `/1` and adds a **look**: colours by name from a small palette, a finish and a few details per part, and soft shading. It is still data: our renderer draws everything; the answer names colours, it never gives a colour code.

The Equipment page draws a rig as a technical side view. There are built-in drawings (refractor, SCT, Maksutov, Newtonian). A person who wants their own telescope's exact look can make one with any AI assistant:

1. In Equipment > Optics > the optical setup > Drawing, they choose **Make a drawing of my telescope…**.
2. They type the telescope's model, their accessories and, optionally, **a link to a picture of their telescope**, then press **Copy the prompt** (`drawing-prompt.txt`, with all three filled in). The link is written into the prompt only: **SkyCtl never opens it** and stores nothing of it. The prompt asks the assistant to open it and match proportions, colours and visible details, and to say so if it cannot open links; the field's help says to attach the picture to the chat in that case (many assistants cannot fetch a link, or cannot fetch that site).
3. They paste the prompt into an assistant and paste its answer back into the app.
4. The app **checks** the answer and lists problems in plain words. It shows a **preview** and saves the drawing **per optical setup** only when the person presses **Save the drawing**.
5. **Reset to the built-in drawing** removes it at any time.

The answer is **data, not markup**. It is declarative JSON that names parts from fixed lists and gives millimetres. **Our** renderer draws them in **our** line style (one stroke weight, our colours, our red theme). No CSS, SVG, HTML, colour, font, URL or script from the answer is ever used ([ADR 0070](../../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md): text from elsewhere is only ever text; no `innerHTML`; `clean_text` before storing).

## The setup's Guiding answer

The optical setup's own **Guiding** answer (`guiding`: `guide_scope`, `oag`, `none`) is what the person says about the rig: the page draws it over the drawing's `guiding` and `train` (an off-axis guider goes before the filter wheel; no guide tube). The stored drawing is not changed.

## The object

| Key | Type and limits | Notes |
|---|---|---|
| `schema` | `"skyctl.drawing/1"` or `"skyctl.drawing/2"` | Another value is refused. The look fields below need `/2`. |
| `style` (`/2`) | `accent`: one palette name; `shading`: `soft` or `flat` | `accent` is the maker's colour (a RedCat's red); a part says `"colour": "accent"` to use it. |
| `colour` per part (`/2`) | `black`, `white`, `grey`, `silver`, `red`, `orange`, `gold`, `blue`, `green`, `carbon`, `accent` | Names only. A colour code (`#ff2200`) is an error. Each name maps to a CSS variable of ours (`--pal-red` ...); in the red theme **every** name maps to a shade of pure red on black (G = B = 0), so no answer can put another colour on a night screen. |
| `finish` per part (`/2`) | `anodised`, `matte`, `gloss`, `knurled`, `grooved`, `painted`, `carbon` | `knurled` draws the grip (a focus ring), `grooved` the fine rings of a RedCat's centre tube, `gloss` a soft highlight. |
| `details` per part (`/2`) | up to 4 of `gear_teeth`, `engraved_scale`, `dew_strap`, `bevel`, `holes`, `logo`, `fins`, `clamp_knob` | `gear_teeth` is the 2GT gear under a helical ring, `engraved_scale` the rotation scale, `dew_strap` a heater band on the dew shield, `holes` the slots of a handle or dovetail. |
| `name` | string, cleaned, at most 48 characters | Shown as text only (tooltip and the setup list). Control characters and `< > { } [ ] \` are removed. |
| `type` | `refractor`, `sct`, `maksutov`, `newtonian`, `ritchey_chretien`, `other` | Chooses the built-in drawing to fall back to. |
| `optical_tube` | 1 to 16 parts, front to back | Each part has `part` (enum below), `length_mm` (1 to 1500), `diameter_mm` (10 to 600), optionally `diameter_back_mm` (10 to 600, for a taper) and `label` (at most 24 characters, text only). The sum is 60 to 3000 mm. |
| `part` enum | `dew_shield`, `lens_cell`, `corrector_cell`, `tube`, `rear_cell`, `focuser_body`, `helical_focuser`, `drawtube`, `adapter`, `spacer`, `field_flattener`, `reducer`, `coma_corrector`, `visual_back`, `rotation_ring` (`/2`) | Each has one fixed look: a dew shield gets its lip line, a helical focuser its grip lines, a corrector cell its secondary disc. Focuser parts belong to the Focuser callout; the rest belong to Optics. |
| `side_focuser` | Newtonian only: `at_mm` (from the front), `parts` (1 to 6, same fields) | The imaging train hangs off it, perpendicular to the tube. |
| `focus_motor` | `at_mm`, `side` (`below`/`above`), `drive` (`knob`, `belt`, `direct`) | `belt` draws a bracket, the motor and the belt to the focus ring (for example an EAF on a RedCat's helical ring). |
| `mounting` | `rings_at_mm` (at most 3), `ring_width_mm` (5 to 60), `handle` (bool), `dovetail` {`from_mm`, `to_mm`, `kind`: `vixen`/`losmandy`}; `/2` adds `ring_style` (`clamp`/`tube_ring`), `ring_colour`, `handle_colour`, `dovetail.colour` | The mount is drawn under the dovetail's middle. |
| `guiding` | `kind`: `guide_scope`, `oag`, `none`; `guide_scope` {`aperture_mm` 20 to 120, `length_mm` 80 to 600, `on`; `/2`: `colour`, `accent`, `ring_colour`} | With `oag`, `train` must contain `oag`. The guide camera is drawn sticking out of the OAG's prism housing, and no guide tube is drawn. |
| `train` | ordered list from `rotator`, `oag`, `filter_wheel`, `camera` (at most 6, camera last) | The **sizes and looks come from the connected devices** (our device catalogue: a ZWO camera, wheel, rotator and AM5 are red anodised), never from the answer. An OAG usually goes before the filter wheel, so the guide star is unfiltered. |

Anything else is refused. An unknown top-level key is ignored, with a note. An unknown part or enum value, a number out of range, a non-number, a missing tube or a wrong schema is an error. Numbers must be finite. Nesting is at most 4 levels below the drawing's own object. **The whole answer is at most 8 KB.** The app takes the first `{ ... }` in the pasted text, so the assistant's chatter around the code block does no harm.

## Errors in plain words (real output of the mockup's validator on `BROKEN_TEXT` in `spec_draw.py`)

- "colour" is not part of a drawing; it was ignored. Known parts: focus_motor, guiding, mounting, name, optical_tube, schema, side_focuser, style, train, type.
- Tube part 1: colour "#ff2200" is not in the palette. Use one of: black, white, grey, silver, red, orange, gold, blue, green, carbon, accent (no colour codes).
- Tube part 2: "lens hood" is not a known part. Use one of: dew_shield, lens_cell, ….
- Tube part 3 (tube) diameter: 1200 mm is outside 10 to 600 mm.
- Guiding is "oag", so "train" must include "oag" (usually before the filter wheel).
- "focus_motor.drive" must be knob, belt or direct.
- (Not JSON) The JSON does not read: Expecting ',' delimiter at line 2, column 3. Ask the assistant to send the JSON again, with nothing else in the block.

Each error names the part by its number and type, gives the allowed range or list, and says what to do. The person can ask the assistant to fix them: a **Copy the problems** button copies them as a follow-up message.

## Storage and safety

- The server stores it per optical setup, as the cleaned JSON, re-validated on the server: the server is the authority, the same rule as ADR 0070. The routes are `PUT` and `DELETE /api/optics/setups/:name/drawing`, tagged `settings` (ADR 0091).
- Labels and the name pass through `clean_text` and are rendered as text nodes only. The renderer draws only rectangles, lines, circles and polygons computed from the numbers, filled from our own palette variables and two shading gradients of ours.
- The picture link is never fetched, stored or shown by the app; it exists only in the text the person copies.
- The look is optional: the **Picture / Line** switch on Equipment draws the same JSON as the `/1` line drawing (for a screenshot, a print, or a taste).
- Changing the drawing never changes the optics. Focal length, aperture and the reducer stay in the setup's own fields: a drawing that says "reducer" changes no plate scale.
- Export and import: the same JSON can be shared between users ("RedCat 71 gen 1 with EAF belt").

## Worked example: William Optics RedCat 71, first generation, EAF on a belt adapter

The JSON is `redcat71-gen1.json`; the flow is shown in `13-drawing-prompt.html` (paste with errors) and `14-drawing-preview.html` (valid, preview), and the result in Equipment in `15-equipment-redcat.html`.

Sourced: 71 mm aperture, 348 to 350 mm focal length, f/4.9, four-element Petzval; the **first generation has a helical focuser with a 2GT gear ring** for a focus motor (later generations focus internally); tube length about 435 mm with the dew shield; OTA 2.8 to 2.9 kg; image circle about 45 mm. Sources: [AstroBackyard, RedCat 71 first look](https://astrobackyard.com/william-optics-redcat-71/), [Agena AstroProducts listing](https://agenaastro.com/william-optics-redcat-71mm-f-4-9-petzval-apo-refractor-telescope-red.html), [First Light Optics listing](https://www.firstlightoptics.com/all-telescopes/william-optics-redcat-71-wifd-apo-f49.html), [Astronomy Now review](https://astronomynow.com/2023/11/21/william-optics-redcat71/).

**Approximate (estimated, not published where I could read them):** every diameter (dew shield 100, lens cell 92, tube 86, helical ring 96, rear 70 and 64 mm); the split of the 420 mm length between the parts; the ring and dovetail positions; and the EAF bracket's position and size. The retailer pages that may list them refused automated reading. The drawing keeps the proportions right to within about 10 %, which is what a side view needs.

### The `/2` look of the RedCat (2026-12-22)

Proportions and details were read off a photograph of a first-generation RedCat (the AstroBackyard picture the owner linked; viewed only, not copied, traced or stored with the mockups): a red anodised dew shield about a third of the tube with a black dew strap around its back half; the red knurled helical focus ring with the gear under it; a black centre tube with fine grooves, held by two black clamp rings with the paw logo and a red slotted handle on top; a red rear lens group with a black rotation ring and its scale; a red slotted Vixen foot; a white guide scope with gold knurled rings; a red ZWO wheel and camera behind. In `redcat71-gen1.json` (now `/2`) the length split changed to match the photo (dew shield 112, helical ring 44, tube 150, rear group 58, rotation ring 16, adapter 22 mm: 402 mm, against about 435 mm published with the dew shield extended); the diameters stay approximate.

The SCT (`C11_RICH` in `look.py`) gets the same treatment: a black gloss tube, silver corrector ring and tapered rear cell, a black Losmandy bar, a silver focuser body and the ZWO devices in red.
