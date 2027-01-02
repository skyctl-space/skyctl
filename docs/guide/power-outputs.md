# Power outputs (12 V ports)

Some computers have switched 12 V ports for the mount, the camera or dew heaters. SkyCtl shows them only when the computer's system declares them ([what it must declare](../reference/box.md)). On any other computer there is nothing to see. This has been tried on a simulator only, not yet on real hardware.

## Switching during a session

**Power** on the rail at the left of the picture (under **Tools** on a phone) opens a card with a switch for each port. A dew heater that is on has a slider, with **−** and **+**, for its power.

A port used for the **mount** or the **camera** stays on while a recording, a meridian flip, a run, a move of the mount or guiding goes on. The switch is greyed with the reason under it. At any other time, switching off the mount's port asks first. Dew heaters can always be changed.

On the deep-sky screen, the switches are in the settings page below.

## Names, uses and power-on

**Settings** (the gear), **Power**, the *12 V outputs* part. Choose a port in the list, then:

- **Name**: what the port is called everywhere.
- **Used for**: Mount, Camera, Dew heater, Other or None. It decides what is locked and what can be dimmed.
- **At power-on**: what the port does when the computer gets 12 V, before SkyCtl has started. Every port is off unless you set it on. For a dew heater set on, also its power.

If SkyCtl restarts or stops, the ports stay as they are.
