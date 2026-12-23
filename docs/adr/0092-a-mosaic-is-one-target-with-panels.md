# 0092. A mosaic is one target with panels

- Status: Accepted
- Date: 2026-12-23

## Context

Mosaic is in the first deep-sky release (owner, 2026-12-23). A plan is a form a person edits; the tree, the dry run and the run are made from it (ADR 0080, ADR 0082), and the server decides every aim (ADR 0070). `aim::Offset::apply`, which the Frame drag uses, shifts by `east / cos(dec)`: right for one frame moved a little, arcminutes wrong for a panel 2 to 5 degrees out at high declination. A meridian flip turns the picture by 180 degrees, and a rotator turn between panels costs time and a re-centring.

## Decision

- **The plan keeps one target**; `framing.mosaic` makes it a grid (1 to 5 each way, not 1 x 1) of panels with stable ids (`pnl_...`), an order (`west_first` by default, `east_first`, `columns`, `custom`; a snake) and a label `P<n>` that is its place in the order. The exposures, rounds and `goal_h` are the target's and count per panel.
- **Geometry** (`skyctl_sky::mosaic`, pure): panel centres on the tangent plane at the mosaic's centre, a frame less the overlap apart, taken back with the inverse gnomonic projection. **One camera angle for all panels.** The sphere turns the panels against each other away from the equator; the check measures the overlap left at the worst corner on the true corners and warns below a third of what was asked. A mosaic over the pole, or one that reaches more than 10 degrees from its object, is refused.
- **One expansion** (`crates/server/src/mosaic.rs`): every enabled panel becomes a target of the form with the id `<target id>-<panel id>`, and the compiled tree, the dry run and the run all read that list, so they cannot disagree. Its aim is the panel's point of the tangent plane (`aim::Offset::panel`, never read from a request), applied to the position the server resolves, before the Sun guard and the limits. The Go to, the centring, the flip, the drift check and *Go back to the plan* use it.
- **The visit order is the person's, per target** (owner, 2026-12-23): `panel_after_panel` (default: all of a panel's rounds, then the next; fewest Go tos, a finished panel is finished) or `round_each` (one round of the blocks on each panel in turn: even depth if the night is cut short, a Go to and a centring every visit; at most 100 visits). `round_each` is one more step of the same expansion: a target per panel and round (`~<round>` after the id), so nothing else is special. A skip of a panel takes its later rounds too.
- **The run** takes the expanded list in order. The rotator turns for the first panel and stays. A skip gives up the target with all its panels, or with `to: "next_panel"` the panel in hand. A panel that has reached the goal in every filter when a run starts is left out (kept in the journal, so a resume leaves out the same ones) unless the plan says `again`.
- **Frames** carry `OBJECT = '<object> P<n>'` and the cards `MOSAIC`, `PANEL`, `PANELID`, `MOSGRID`, `PANELRA`, `PANELDEC`. Nothing is stitched on the box.

The field of one panel and the camera's angle are kept in the plan (filled by the server when it is saved), because the tree and the dry run are pure functions of the plan.

Where this differs from [the design note](../project/deep-sky/mosaic/server-design.md): the geometry is in a module of its own (`skyctl_sky::mosaic`); there is one tree target per panel (and per round), not child nodes, with `-` and not `#` in the id; `west_first` orders by right ascension in the grid's own lines, which is the order of setting at any hour; frames stay in the flat folder per target and filter (named after the panel), not nested `P4/<filter>`; `GET /api/sky/framing` takes its existing `angle` and does not answer the time per panel (the page has the blocks); the status is `status.plan_run.panel`, and the run bar's sentences carry the panel in the target's name. Not built: the warning for a panel with frames that an edit moves.

## Alternatives considered

- One plan target per panel, made by the page. Every edit of the exposures or the framing would have to be repeated, and nothing would tie the panels together.
- A camera angle per panel that keeps them square. Rotator only, a turn and a re-centre per panel. Later.
- Child nodes of one tree target instead of one tree target per panel. The journal, progress and the run's skip and retry already work per target; a `#` in a panel id would also collide with a step's round suffix.

## Consequences

A plan without a mosaic compiles and runs as before. A mosaic's stored object position is what its panels are laid out from (the Go to resolves the object again and applies the panel to that). Changing the optics after saving leaves the stored field: save the plan again. Changing the number of columns or rows makes new panel ids; the frames of the old ones stay and no longer count. Progress reads the runs the box still has, so a done panel is forgotten when its runs are pruned. Tested on simulators only.
