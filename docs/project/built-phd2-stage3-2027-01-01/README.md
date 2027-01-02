# Built: PHD2's advice about the calibration and the one-time settings notice (PHD2 parity 3.1), 2027-01-01

Built screens at 1180 x 820, Gloves size (the size the browser suite is pinned to), night theme and strict red theme (`-red`), simulators only, beside the approved mockup [02-calibration-alerts](../mockups-phd2-parity-2027-01-01/README.md) (`shots/02-calibration-alerts-N.png`; issue #1445). The status is played back with PHD2's advice put into it (the checks themselves are tested by the golden vectors and the engine tests).

Frames: 1 Monitor, the Guiding card with the advice line and the status bar's warning (mockup 1); 2 Equipment, the guide camera Inspector with the calibration block and the advice box (mockup 2); 3 the phone, status only (mockup `05-phone`); 4 the one-time notice *Guiding now uses PHD2's settings* in the status bar (not drawn in M2, drawn here as the bar's ordinary info line, plan section 9).

## Differences from the mockup, each with its reason

1. **The Guiding card is idle and empty in the built frame.** The mockup is drawn in the middle of a night (graph, 0.62″ RMS, the run bar running, a target in the Live view). The simulator has no run here; the advice line and its place (under the numbers, above the buttons) are as drawn. The card's buttons are greyed with their reason ("The mount is not tracking") because the simulated mount is not tracking in this frame.
2. **The Guiding card's second line is only *Guiding works; this is advice.*** The mockup writes *Calibration 22:58, west.* before it; the card has that fact under **More**, and a sentence built from two pieces is against ADR 0053.
3. **In the Inspector the calibration block sits above the Corrections block**, as drawn, but the built Inspector has no *Corrections* heading line "for this guide camera on the AM5" beside it (that is the M1 screen's own difference, listed in [built-phd2-corrections](../built-phd2-corrections-2027-01-01/README.md)).
4. **Calibrate again is greyed with its reason** when the mount is not tracking or the optics are missing (the same gates as the Guiding card's button); the mockup draws it open. The reason is written under the buttons, as the guidelines ask.
5. **The small line under the buttons is one key** (*Advice, as PHD2 gives it: guiding goes on. PHD2: calibration sanity check*), one paragraph; the mockup breaks it in two lines.
6. **Keep it** is a quiet button at the right of the row (the mockup's ghost button); it is remembered in the browser per calibration and advice (`localStorage`), not on the box: two screens of one box each keep their own.
7. **Frames 5 of the mockup (the six lines word for word) is a table of the mockup, not a screen**; the texts are in the catalog (`deepsky.caladv.*`, `notice.guide.cal_*`). The sixth line of that table, *the guide speed changed since the calibration*, is not built: no mount driver reports its guide rates, so there is nothing to compare (the check is ported and tested, `phd2::calcheck::speed_changed`).
8. **The simulated guide camera's own picture and 2.32″/px** are shown instead of the invented rig of the mockup: data, not design.
9. **The phone shows the advice in the status bar only**, as drawn in `05-phone` (status only).
