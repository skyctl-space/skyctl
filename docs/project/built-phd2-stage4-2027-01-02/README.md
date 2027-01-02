# Built: the min move on Auto (PHD2 parity 4.1), 2027-01-02

Built screens at 1180 x 820, Gloves size (the size the browser suite is pinned to), night theme and strict red theme (`-red`), on the simulators only, beside the approved mockup M1 ([01-corrections](../mockups-phd2-parity-2027-01-01/README.md), `shots/01-corrections-1.png` for Auto and `-7.png` for an own number; issue #1445). The guide camera is the simulated one with a 644 mm focal length and 3.75 um pixels: 1.20″/px, so Auto is 0.28 px as in the mockup.

Frames: `01-min-move-auto-1` both fields on Auto (mockup 1); `02-min-move-own-dec-2` RA on Auto and Dec typed as 0.35 px, with the way back (mockup 7). Each also in red. Only the min move fields and the line under them are new; everything else on the Inspector is what stage 2.4 and 3.1 built.

## Differences from the mockup, each with its reason

1. **The Inspector is scrolled to the min move fields** in the frames (the built Inspector is taller than the drawn one, the simulated guide camera shows its picture and numbers above Corrections, and the mount is a simulator): the frame is the part that changed, not the whole column.
2. **The field is a number input with the tag drawn over its left side** (so the Enter and leave-the-field rules are the same as every other number of the block). The mockup's field reads *0.28 px*; the built field reads *0.28* under the label *Min move RA (px)* (the unit is in the label, as for every field of the block since stage 2.4). The field is a text field with a decimal keyboard (not `type=number`, which shows the operating system's decimal mark in every language): the number is written with the page's language (0.28 in English, 0,28 in French and Spanish) and either a point or a comma is read back.
3. **The tag is the mockup's pill** (an outline in the info tone, a word, never a colour alone), at 12 px because nothing on the page is under 12 px (`check-font-floor`); the mockup draws it at 11 px. In the red theme it is red like the rest, as drawn.
4. **The sentence under the fields changes with the state** (five keys: both on Auto, Auto with no optics yet, RA Auto and Dec own, Dec Auto and RA own, both own), where the mockup draws two of them. The way back is a link per own axis, *Dec back to Auto (0.28 px)*, beside PHD2's name (*PHD2: Minimum Move, smart default*); the mockup puts one link at the end of the sentence. With two own axes there are two links.
5. **The PHD2 name wraps to a second line** when the sentence is long (as in frame 2); the mockup keeps it on the same line at its narrower type.
6. **The Guiding Assistant's lines** (not in the mockup, part of the same PR): the min move rows of the results table read *Auto (0.28 px)* where PHD2's estimate was over 1.25″ and fell back to the smart default, and *Apply* then puts the axis back on Auto instead of copying the number.

7. **Not part of this change, left as it is:** the Optics card's badge *None chosen* is cut off (*NONE CHO*) in the mockup-sized card at this width, in the built Devices view; this pull request does not touch that card.
