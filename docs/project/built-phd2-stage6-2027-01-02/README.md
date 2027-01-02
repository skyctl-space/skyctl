# Built: PHD2 parity stage 6 (the dither pattern), beside mockup M3

Screens of PR 6.2 at 1180 x 820 on the simulators (the box is called "skybox"), night theme and strict red (`-red`), next to the approved mockup
[03-dither-pattern](../mockups-phd2-parity-2027-01-01/03-dither-pattern.html) (its pictures are `../mockups-phd2-parity-2027-01-01/shots/03-dither-pattern-N.png`).

| Built | Mockup | What it shows |
|---|---|---|
| `03-dither-pattern-1[-red].png` | `03-dither-pattern-1` | Night > All night > Advanced, Walk chosen (the default) |
| `03-dither-pattern-2[-red].png` | `03-dither-pattern-2` | Spiral chosen; RA only on and greyed because Dec guiding is Off, with the reason and the way out |
| `03-dither-pattern-3[-red].png` | `03-dither-pattern-3` | Monitor > Guiding card after 14 dithers, with the pattern line |

## Differences from M3 (each is a decision of the build, for the owner's review)

1. **The Advanced fold is scrolled inside the Inspector**, so the built screens start at *Advanced* (the mockup's Inspector had the fold open with room). The order is the mockup's: distance and settle, the three tiles, the sentence, RA only, centre after the flip.
2. **The pictures, the names, PHD2's names and the sentence are as drawn.** The Random tile's note is ours (the mockup drew only Walk's and Spiral's): "Random: each dither a step drawn at random, up to the distance on each axis (PHD2's way, drawn from the seed so the night can be played again). Near the edge of the guide frame the step is turned back inside."
3. **A glossary line** ("Dither pattern" with its (i)) sits under the sentence; the mockup had none. Every new control a first-time user needs gets a term (AGENTS.md, the guided tour is data).
4. **RA only** is a switch with the hint under its label (the switch component's own layout) and not the mockup's two lines; when it is greyed the reason is a line under it and the link *Equipment*, as in the mockup. It is the same switch, free, when Dec guiding is on; with North only or South only Dec still dithers for Spiral and Random (PHD2 guides Dec both ways until the settle ends), so the switch stays free there too.
5. **The Guiding card's line** reads "Pattern: Walk · 10″ a step" under the existing "Dithers: 14, not settled: 0" line, not the mockup's one line "Dither 10″ by the plan's walk · 14 done, all settled": two keys that each hold one sentence in every language, the existing one unchanged. It appears once the run has dithered, because the card does not read the plan.
6. **Dither now uses the pattern of the run's last dither** (the spiral keeps its place), the walk before any; the mockup said "the plan's pattern and distance when a plan is loaded". The distance is still the amount typed under *More*.
7. **Summary of the fold** (under "Advanced") ends with the pattern word: "dither 10″, settle 5 s, spiral".
8. **Phone:** none of this is on a phone (deep-sky phone is status only).
