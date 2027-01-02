# Built: the correction settings (PHD2 parity 2.4), 2027-01-01

Built screens of the guide camera Inspector (Equipment) at 1180 x 820, Gloves size, night theme and strict red theme (`-red`), simulators only, beside the approved mockup [01-corrections](../mockups-phd2-parity-2027-01-01/README.md) (`shots/01-corrections-N.png`). Frames: 1 default view, 2 Advanced with the two axis boxes, 3 the method list, 4 Advanced further down (longest pulses, largest move), 5 other methods (RA Follow the trend, Dec Filter out the seeing), 6 Dec guiding Off. `-phone` is the phone: status only, none of this is edited there (as drawn).

## Differences from the mockup, each with its reason

1. **Min move has no Auto tag**: the smart min move is stage 4.1 (PR 4.1); the two fields stay numbers (0.15 px default) and take PHD2's range, 0 to 20 px.
2. **Subframes row and the greyed subframes frame (8) are absent**: stage 7.2.
3. **The Advanced fold's closed line is unchanged** (gain, binning, SNR) and not the sentence of mockup 1.9: the sentence depends on Auto and subframes. Listed in panels.md as not built.
4. **The method list opens inline under the picker, not as a floating pop-over**: the Inspector column clips a floating layer; the rows (our name, PHD2's name, one line) are as drawn.
5. **The built screens are in the Gloves size** (larger controls, the browser suite's size); the mockup is drawn in Standard, so less fits above the fold.
6. **Each PHD2 name is shown small at the right of the name and under the values as "PHD2: <parameter names>"**; the parameter names are kept in English in every language on purpose.
7. **The Guide camera panel is also showing the simulated guide camera's own picture and 3.22 arcsec/px** instead of the invented rig of the mockup: data, not design.
8. **Largest move a frame defaults to 10 px** (decision D2) and is not the old 5 px; settings saved by an older version that still hold 5 px follow the new default (plan section 9).
