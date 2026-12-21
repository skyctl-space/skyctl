# Deep sky: the map, the Sequence and the Monitor

**Read this first.** The deep-sky screen is **off unless the box is started with `SKYCTL_DEEPSKY=1`**; without it you see the solar and planetary screen described in the rest of this guide. Everything below is **tested on the simulators only**: no part of it has run on a real deep-sky night yet. The sky map is the same one the [sky sheet](sky.md) opens on the solar screen.

The deep-sky screen has workspaces: **Plan**, **Frame**, **Sequence**, **Monitor**, **Review**, **Equipment** and **Logs**. This page covers the map (Plan, Frame and Sequence), the Sequence workspace and the Monitor's picture.

## The sky map in Plan and Frame

Plan and Frame show the same sky map as the Sky sheet, each tuned for its job. Nothing on the map ever moves the mount by itself.

* **A tap selects.** Tapping an object selects it, in that workspace's own selection (Plan and Frame do not share one). It sends nothing to the mount. Tapping empty sky selects nothing.
* **Plan** has the map in the middle and, on a tablet or a computer, two panels beside it. **Plan** lists the plan's targets, numbered in order; the same numbers sit on the map with a line between them, in order. **Target card** shows what you tapped (on the map or in the list): what it is, tonight's altitude curve (the dark hours shaded, the plan's lowest altitude dashed, the time the plan images it as a band), when it is highest and how far the Moon is. **Go there now** on the card asks the box first and tells you in words where the telescope would turn; only the button you press after that moves the mount. It is greyed with its reason while a recording runs. On a phone the card stays under the map.
* **The plan list.** Each row has a **Not before** time (empty means at once after the target before it), the window the box worked out for it, its blocks and how many warnings the check found. The row's menu (the three dots) moves it up or down, sorts the targets by start time, turns it off or removes it from the plan, with **Undo** for ten seconds. **Start times need the new run (coming soon)**: they are kept in the plan and checked, and a run follows them once the plan run is built. The card shows the check's words for the target: a short window, a start time that has passed, a target too near the Moon or the Sun.
* **The plan picker** at the left of the toolbar switches between plans and makes a new one, duplicates, renames, imports, exports or deletes the plan (it asks first, and Undo brings it back). The plan is kept on the box: if you change it on a second device, the first says so and offers **Read the plan again** instead of writing over it. A plan that is being run is greyed with its reason.
* **Frame** presses the **Frame** button for you at the start: the map opens on the selected object (or on the mount) at three times the camera field's larger side. A chip says so while a recording runs.
* **Layers** (the button on the map) chooses what is drawn: stars, names, constellation lines, the camera's field, the horizon, the Moon and planets and so on. **Each view keeps its own choice**: switching a layer off in Plan does not change Frame, nor the Sky sheet. The choice is kept on this device.
* On a **phone** Plan and Frame are in **More**, read only: you can look, zoom and change Layers, but not act.
* While the Sky sheet is open the workspace's own map lets go of the picture until you close the sheet.

## The Sequence workspace

Sequence puts the sky map in the main area, **at least 60 percent of the width** of the workspace, and a column on the right. It is not shown on a phone.

The column has four tabs:

1. **Target form**: one target by hand (name, exposure, gain, frames, filter, files as FITS per frame or SER), a filter plan of several filters in turn, **Centre on** the target, and one **Solve** and **Sync to this solve**. The target is the one you chose: open an object's card (**Find a target**) and press **Use as target** (or **Add to plan**); looking at another object never changes it. The first time, SkyCtl makes *Plan 1* for it. **Sync to this solve** asks first and moves nothing. This is the part that works today.
2. **Inspector**, 3. **Dry run** and 4. **Tonight timeline**: **coming soon**. They say so on screen.

Under the tabs is **Run state**, always in sight: start, pause, resume and abort of the Target form's run, progress, the end time and **Stop motion**. Under it the **Flip** strip (the meridian flip, step by step) is also **coming soon**.

**Width of the column.** Drag the edge of the column, or open its menu and choose **Narrower column**, **Wider column** or **Reset width**. The width is kept on this device for each screen size, and the map always keeps its 60 percent.

**Map only.** The button at the top of the column (or **Map only** in its menu) hides the column so the map takes the whole width. **Run state does not disappear**: it becomes a thin bar across the foot with its sentence, **Stop motion** and **Pause run** (Resume while paused). **Show plan** on the map's edge brings the column back, on the same tab. It never opens or closes by itself, not even when a run starts or ends.

**What a tap does on the Sequence map.** The map shows objects and the Moon and the meridian, with constellation lines and star names off. It shows the whole sky as you left it and **never moves by itself**. A tap selects nothing of the run and sends nothing: it puts a chip on the map with the object's name and **Open in Plan**, which takes you to Plan with that object selected.

### Coming soon on the Sequence map

These are designed and not built, so do not look for them yet: the sequence tree (several targets, dusk to dawn), the running target marked *next* on the map, dragging a row of the plan list, **Move frame** (dragging the camera's field in Frame), the night strip in place of the three-day time bar, and **recovery after a restart or a power cut** (the Run state says *Coming soon* in one line).

## The Monitor and Focus assist

The **Monitor** has one picture that **follows the sequence**: it shows the frame being exposed, or the last finished one, with a progress bar to the next frame. While a run is paused it says so and keeps the last finished frame. There is no Video or Still choice here: the camera's mode is set in the Target form. Under it are the test exposure, the screen stretch (display only) and the histogram of the raw frame.

**Focus assist** is a switch under the picture. When it is on, a chip on the picture shows the **HFR** (half-flux radius of the stars: smaller is sharper) and the **number of stars** of the last finished frame, with a short **sparkline** of the HFR of the last 20 frames. It takes no extra exposure: it reads the frames the sequence already takes, so the numbers are as new as the last frame. With no star it says "No star could be trusted in the last frame". It is greyed with its reason unless the profile is Other and a camera is connected. Star boxes on the picture are not drawn yet.

With Focus assist on, a **star zoom** appears on the picture: a small magnified view of the brightest star in the live picture, at 2, 4 or 8 times (the buttons beside Focus assist). It only looks at the picture the box already has and sends nothing to the camera or the mount; it finds the star in your browser, so it can pick a hot pixel cluster or a bright star other than the one you want. There is no Bahtinov mask analysis.

**Run a focus loop** runs the autofocus on stars: the focuser sweeps around where it is, the HFR is measured at each position and the focuser goes to the smallest. It moves the focuser, so it **asks first** and is greyed with its reason while a sequence is exposing (pause it first), when no focuser is connected, or when the camera is not in Still. While it runs the button becomes **Stop focusing**. The loop needs stars: the simulators have none, so it is tested there only for its wiring, and **the real star measurement has not been tried on a sky**.

## Cooler, filter names and focuser in Equipment

You do not need the solar screen on a deep-sky night. In **Equipment**, **Camera extras** has the camera's **cooler**: the same switch, target temperature, sensor temperature and power, history line and (where the camera has them) fan and anti-dew heater as on the solar screen, and the same words. The cooler is yours: SkyCtl never switches it on or sets its target by itself, and a camera without a cooler says so. **Devices** shows the filter wheel's **names and slot count** under its row (**Name the filters**). **Focus** has the focuser's **position, step size, minus and plus, and Stop**, greyed with the reason while a recording runs, and the **star size** (**Measure**, or **Keep measuring**), which needs the Other profile and a camera. All of it uses the same routes as the solar screen; only the layout is new, and none of it has been tried on real hardware beyond the simulators.

## Darks and flats in Equipment

**Calibration library** (Equipment) is the solar screen's **Darks and flats** sheet in place, so a deep-sky night does not need the solar screen. It shows the three steps (flat, flat dark, dark) with **Take new**, **Choose** and **Skip**, and the **Library** button lists the masters: what each was taken with, whether it fits the camera now (and the settings that differ), and which one is applied. The routes, the words and the rules are the same: a dark or a flat needs the cap or the diffuser on, so everything that starts one is greyed with its reason while a recording or a sequence runs, and the masters are kept as before (the frames are deleted only after the master is saved and read back). SkyCtl never switches the cooler for a dark: set it yourself, as on the solar screen. The message "The dark no longer fits" in the status bar still opens the sheet. A phone does not show this panel. Deleting a master here is not offered (the solar screen has no such button either; use the file manager).
