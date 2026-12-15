# 0071. A box has a mode, chosen once

- Status: Proposed (nothing is built; the code comes with the setup track, slice 1)
- Date: 2026-12-15
- Refines: [0021](0021-use-profiles.md) (profiles), [0094](0094-a-box-has-a-name-and-a-first-run-setup-kept-on-the-box.md) (the `box` key)
- Number: 0071 is the number the architecture proposal reserved for this decision; it is written now because slice 1 needs it.

## Context

ADR 0021 gave the engine a profile (`sun_white`, `sun_ha`, `moon`, `planet`, `other`): what is imaged tonight. A person changes it often, even
within one evening. A larger question sits above it. SkyCtl is meant to grow beyond solar and planetary imaging (deep sky is planned), and the
first-run wizard has to ask what the box is for before it can show the right words, rail and defaults. That is not the same question, and the
two must not be mixed up.

## Decision

1. **Mode** is what kind of imaging the box is for: `solar` (Solar and planetary) now; `deepsky` later. It is a property of the box, kept in
   `box.mode` (ADR 0094), chosen once in the wizard, and it decides which families of screens, controls and defaults exist.
2. **Profile** stays as ADR 0021 made it: what is imaged now, inside the mode. `solar` mode has the profiles `sun_white`, `sun_ha`, `moon`,
   `planet`, `other`. A mode has its own list of profiles; the profiles of another mode are not offered.
3. **The two never switch each other.** Changing the profile never changes the mode. Changing the mode is a Settings action (Settings > Box)
   that says what changes, takes effect on the page at once, and sets the profile to that mode's default only when the current one does not
   belong to it. It is refused while a recording runs.
4. **Today there is one choice.** The wizard and Settings show `Solar and planetary` as the one available option and list the others
   (`Deep sky`) as coming, greyed with the reason written under them (ADR 0021's rule: grey with a reason, never hidden). `PUT /api/box` with
   `mode: "deepsky"` is answered 400 with the key `error.box.mode_not_supported_yet`: the one refusal that comes from what is not built.
5. **The mode adapts the screen, like the profile.** It decides words, which tabs and rail cards exist, and defaults. It never locks the
   hardware API: a route that exists works in every mode.
6. **The first profile is chosen in the same step**, so that a person who images the Moon never meets Sun words. It goes through the existing
   `PUT /api/profile`.

## Alternatives considered

- One concept (the profile only). Deep sky does not fit the profile list: its profiles would be targets, its screens a different tree.
- A mode per session. A mode changes the whole screen; asking it every evening is the profile's job.
- A hidden mode, derived from the camera. A cooled camera images the Sun as well as a nebula.

## Consequences

Slice 1 adds a field and one greyed option and changes nothing for a solar box. Deep sky can later add a mode with its own profile list
without touching ADR 0021. The cost is two words to explain; Settings > Box says it once: "Mode: what kind of imaging this box is for.
Profile: what you are imaging tonight."
