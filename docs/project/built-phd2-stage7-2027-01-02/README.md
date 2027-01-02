# Built: PHD2 parity stage 7.2, the subframes setting (2027-01-02)

Screenshots of the built screens at 1180 x 820, Gloves size, on the simulators (computer name `skybox`), night and red (`-red`), beside mockup M4 (`docs/project/mockups-phd2-parity-2027-01-01/04-subframes.html`) and M1's Advanced fold. Taken by `web/e2e/stage7-shots.mjs`.

- `04-subframes-1`: the Guiding card on Monitor, under More: the guide picture with the box drawn live over the dimmed last whole frame, and the chips *Reading a box of 64 px around the star* and *Whole frame 0:04 ago*.
- `04-subframes-2`: the guide camera's Inspector, Advanced: the switch *Read only a box around the star* after *Largest move a frame*, its hint and `PHD2: Use Subframes`.

## Differences from the mockup

- The box is 64 px here (the simulated camera's smallest region); the mockup draws 70 px. The side is `2 x 12 + 1 + 16` rounded up to the camera's steps.
- The picture sits under More in the Guiding card (where the guide picture already lives), not in a larger view; the Inspector's own picture does not draw the box.
- The chips use the existing `lv-chip` look; the warning chip *Star lost: reading the whole frame* (status `whole_frame_because: lost`) is built but not shown here: the simulators cannot lose the star on demand outside the engine tests.
- The greyed state (camera without a region of interest) is not shown: no simulator lacks one; the browser test covers the enabled switch and the unit tests the reason line.
- The Advanced fold's closed line still reads gain and binning; the mockup's M1.9 summary is not changed by this stage.
- Tested on simulators only. How long each real camera takes to change its region is a stage H check.
