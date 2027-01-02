# Polar alignment (deep sky)

!!! note "Status"
    Built and tested on the simulators only. It has not turned a real mount or looked at a real sky; the checks for each mount are in the [hardware checklist](../project/hardware-checklist.md), section 17.

Polar alignment points the mount's right-ascension axis at the celestial pole. SkyCtl measures how far off it is from three plate-solved pictures, then shows the error live while you turn the mount's altitude and azimuth screws. It lives in **Equipment**: choose the **Polar alignment** row (under Tasks); the Inspector beside the list is the screen. On a phone the Run state card shows one status line (the two numbers while you adjust) and **Stop motion**; the screen itself is on a tablet, laptop or desktop.

## Before you start

For the first rough alignment by hand, a line under the description says how far true north is from a compass needle at your site (the magnetic declination, from the World Magnetic Model, computed on the computer). Information only.

The list shows each thing the run needs, with a tick or a cross and a sentence: the site is set, the mount is connected and equatorial (not for *I turn it*), the camera is open and ready to take single frames (the screen sees to that by itself), the plate solver is ready, and the turn is clear of the mount's limits, the horizon and the Sun. **Start** stays grey until every line is ticked and the first line that is not is written under the button. If the tube is close to the meridian you are asked which side of the mount it is on; near the pole you say that the counterweight is down.

Choose the **direction** (the page proposes the one that turns away from the meridian) and the **turn between pictures** (30 degrees by default, 20 to 45 work best).

## Who turns the mount

- **The computer turns it.** Pressing **Start** asks first: the mount will turn slowly about its right-ascension axis, so many degrees in two steps. Nothing else moves. **Stop motion** is on the screen the whole time and stops the turn at once. A run never turns the mount without that tap.
- **I turn it.** Nothing moves. After each picture the screen says how far to turn the axis by hand (or with the pad), and you press **I turned it**.

## The run

*Point 1 of 3* is the mount where it stands; the computer takes a picture and solves it (up to three tries, the last with a longer exposure), turns, and does it again. The list shows each point as waiting, in progress or solved. A failure (the mount did not turn, the declination moved, a limit was reached, the link was lost, the stop was not confirmed, no picture could be solved) is written as a sentence with what to do, and nothing goes on by itself: **Try again**, **Return** (turns back by the angle the turns made, after a confirmation) or **Finish**.

## Adjusting

After the three pictures the screen shows two big numbers: the **altitude** and the **azimuth** of the axis, in arcminutes, each with an arrow and words ("Lower the axis by 4.2′", "Move the axis 1.1′ toward the west"). Turn the screws a little, wait for the next value, and go on until the total is inside the dashed circle of the bullseye (within 3′). A value older than 30 seconds is dimmed with its age. A picture taken while a screw moves is trailed and is skipped; that is normal.

On the live picture (Monitor) a ring marks a bright star and a dashed target shows where that star will be once the axis is right; when the target is outside the picture an arrow points to it and a chip gives the distance. If no star is usable, or the updates are paused, a chip says so.

Buttons: **Pause updates** (they also stop by themselves after 15 minutes without a change), **Measure again** (three new pictures along the same arc, after a confirmation), **Return**, and **Finish**. Finish keeps the last value, marked as not measured again.

After the screws are turned the mount's learned pointing is out of date: solve and sync again, and calibrate the guiding again.

## What the computer remembers

When a run ends with a value (**Finish**, or **Return**), SkyCtl keeps it: the time (UTC), how far the axis was to raise and to move, and the total error in arcminutes. Nothing about where the site is. The results belong to the optical setup in use (without one, to the computer), at most 20 of them. When you start again, the screen says **Last alignment: 2.0′ off the pole, 3 days ago** and lists the last four before it, each marked *measured* or *last live value (not measured again)*. The direction and the turn between pictures are those of the last run: change them as you like.

A saved result says nothing about a mount that has been moved since, and the screws cannot be turned back to it: use it as a guide to how well the last night went, not as a state to return to. The total of the last result is also the "before this run" figure of the next one, even after the computer was restarted.
