# Mosaic: server design note (2026-12-23)

What the screens in this folder need from the server. Written against `origin/main` of 2026-12-23, before the server slices were built; where it differs from [ADR 0092](../../../adr/0092-a-mosaic-is-one-target-with-panels.md) and the code, those win. Nothing is tested on hardware.

### What exists

* `plandoc::Framing` already has `angle_deg`, `offset_east_arcmin`, `offset_north_arcmin` (the Frame drag) and a placeholder `mosaic: Option<Value>` ("later (tiles); kept as it is"). `plan-workspace.md` already says a mosaic target compiles to one target node per tile.
* `skyctl_sky::framing::corners()` computes a rotated frame's corners on the tangent plane (gnomonic, with the parity of the camera). `inverse_gnomonic` is private.
* `aim::Offset::apply` shifts by `dec + north` and `ra + east / cos(dec)`. **That is not the tangent plane**: right for one frame dragged a little, wrong by several arcminutes for a panel 2 to 5 degrees out at Dec +60 (the error grows with the square of the offset and with tan(dec)). Panels must not go through it.
* `plancompile::target_node` emits, per target: an optional wait, `slew_center` (or `slew`) with `object_id` and the offset, `rotate` with `sky_angle_deg`, autofocus, the blocks, the triggers.
* Re-centre, the flip (ADR 0077, 0079) and *Go back to the plan* all aim through `Aim` (`planrun.rs`: `crate::aim::Aim::new(&self.object_id, self.offset)`).

### Data model (in the plan's form)

```jsonc
"framing": {
  "angle_deg": 102.0,                      // the whole mosaic's sky angle (top edge, north through east, ADR 0071)
  "offset_east_arcmin": 12, "offset_north_arcmin": -6,   // the mosaic's centre from the object, as for one frame
  "mosaic": {
    "columns": 3, "rows": 2,               // 1..5 each, not both 1
    "overlap_pct": 15,                     // 5..50, the same both ways
    "order": "west_first",                 // west_first | east_first | columns | custom
    "visit": "panel_after_panel",          // panel_after_panel | round_each (question 1)
    "panels": [                            // made by the server from columns x rows; the client sends only what it changes
      { "id": "pnl_7c2", "col": 0, "row": 0, "enabled": true, "seq": 1 },
      { "id": "pnl_91a", "col": 1, "row": 0, "enabled": true, "seq": 2 },
      // ...
    ]
  }
}
```

* A **panel id is stable** (`pnl_` + 3, minted like block ids) and is what frames, progress, folders and the run refer to. The label P1..P6 is `seq` (the order); it is display, never a key.
* Changing `columns` or `rows` makes new panels (new ids); frames of the old ones stay where they are, and Review shows them under "an earlier layout". Changing `overlap_pct`, `angle_deg` or the offset keeps the ids, and the Check warns when a panel that already has frames moves by more than a tenth of its size.
* **The exposures are the target's** (`blocks`, `order`, `rounds`): every panel takes all of them. `goal_h` is read **per panel**. No per-panel exposure plan in the first release.
* `visit`: `panel_after_panel` compiles to the panels one after another, each with the target's whole block loop. `round_each` compiles to `rounds` loops, each visiting every enabled panel with one round of the blocks (more Go tos and centrings; even depth if the night is cut short).
* Limits: 25 panels, the mosaic's half-size plus the offset within 10 degrees (so every panel aim stays within the existing `MAX_OFFSET_ARCMIN` budget), a panel overlap after the fan (below) of at least a third of `overlap_pct`, else a Check warning.

### Geometry (pure, `crates/sky/src/framing.rs`)

`mosaic_panels(ra_h, dec_deg, fov, angle_deg, parity, columns, rows, overlap_pct, offset) -> Vec<Panel { col, row, xi, eta, ra_h, dec_deg, angle_deg, corners }>` plus `smallest_overlap_pct`:

* The panel centres are laid out on the tangent plane at the mosaic's centre, along the rotated picture axes (step `width * (1 - overlap)` and `height * (1 - overlap)`), then taken back to the sky with `inverse_gnomonic` (made public in the crate).
* **One camera angle for all panels**: the sky angle of each panel at its own centre then differs from the mosaic's by the meridian convergence (about `delta_ra * sin(dec)`: some 2 degrees for the outer columns of the example at Dec +61). Nothing turns between panels; the panels are drawn and checked with their true corners, and `smallest_overlap_pct` reports what is left at the worst corner. A per-panel angle that keeps them square (NINA's "preserve alignment") needs a rotator turn per panel: later (question 2).
* `order`: `west_first` sorts by the hour angle at the middle of the target's window (the side that sets first goes first) in a snake; `east_first` the opposite; `columns` snakes by columns; `custom` keeps `seq` as sent.
* Tests: corners of a 1 x 1 mosaic equal `corners()`; overlaps measured on the sky equal `overlap_pct` at the equator; the fan at Dec 60 matches the formula; a mosaic over the pole is refused.

### Aim, compile, run

* `aim::Aim` gains a **panel form**: the object id, the mosaic offset, and the panel's tangent-plane `(xi, eta)`; the server resolves the object (ADR 0070 R1) and applies the panel with `inverse_gnomonic` before the Sun guard and the limits, which judge the real destination. Nothing in a route takes a panel's RA/Dec from the client.
* `plancompile`: a mosaic target compiles to one child node per enabled panel, id `tgt_x#pnl_y`, each with its own `slew_center` (panel aim) and its blocks; the `rotate` node once at the start of the target (one angle). Triggers stay the target's. A target without `mosaic` compiles exactly as today (golden unchanged).
* The **flip**: the runner flips between frames as today (ADR 0077); ADR 0079's re-aim uses the **current panel's** aim. A frame turned by 180 degrees covers the same sky, so the rotator does not move at the flip (ADR 0048 turns the frames over). Re-centre and *Go back to the plan* use the panel aim too: all three read one `current_aim()`.
* **Skip panel**: `POST /api/run/:id/skip` takes `{"to": "next_panel"}` (default stays the next target); `moves`, ask first, as Skip target.
* **Next night**: the run starts the target at the first enabled panel short of its goal (`/progress` per panel); a done panel is never retaken unless the person says *Take it again* (sets `enabled` and clears nothing).
* Status: `status.run.current.panel = { id, label: "P4", n: 4, of: 6 }`; the run bar's sentence keys get a `{panel}` parameter (`messages.en.json`, ADR 0053: one key per sentence, no pieces).

### Files and headers

* Folder: `<night>/<target>/P4/<filter>/...` (the label at the time of the frame; the id is in the header). One drive folder as today (no move, no rename).
* FITS: `OBJECT = 'Heart and Soul P4'` (the way other tools name mosaic panels, so a stacker that groups by object keeps them apart), plus `MOSAIC = 'Heart and Soul'`, `PANEL = 'P4'`, `PANELID = 'pnl_91a'`, `MOSGRID = '3x2'`, `PANELRA`, `PANELDEC` (the planned centre). Metadata stays UTC.
* Nothing is stitched on the box (raw data is the product). Review's layout is each panel's best frame drawn at its place, a display.

### API

| Route | Tag | Change |
|---|---|---|
| `PUT /api/plans/:id` | settings | the form carries `framing.mosaic`; validation as above |
| `GET /api/sky/framing` | read | new query `columns`, `rows`, `overlap_pct`, `order`, `angle_deg`, offset: answers every panel's centre, angle and corners, `smallest_overlap_pct`, the covered size, the time per panel with the target's blocks |
| `GET /api/plans/:id/check` | read | the model night per panel (the strip's segments, what does not fit), the overlap warning |
| `GET /api/plans/:id/progress` | read | light kept per panel and filter, beside the goal |
| `POST /api/run/:id/skip` | moves | `{"to":"next_panel"}` |
| `GET /api/run/:id/frames` | read | each frame carries `panel_id` and `panel` |

No route moves the mount because of the mosaic itself; *Go there now* on Frame sends the selected panel's aim through the existing Go to (ADR 0070, asks first).

### What moves the mount

Only what moves it today: the run's Go to and centring per panel (on the run's own record, ADR 0082), the flip, re-centre, *Go there now* (asks), Skip panel (asks). The rotator turns once at the start of a mosaic target, never during a frame.
