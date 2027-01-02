# Power outputs (12 V ports)

Some computers have switched 12 V ports for the mount, the camera or dew heaters. SkyCtl shows them only when the computer's system declares them ([what it must declare](../reference/box.md)). On any other computer there is nothing to see. This has been tried on a simulator only, not yet on real hardware.

## Switching during a session

**Power** on the rail at the left of the picture (under **Tools** on a phone) opens a card with a switch for each port. A dew heater that is on has a slider, with **−** and **+**, for its power.

A port used for the **mount** or the **camera** stays on while a recording, a meridian flip, a run, a move of the mount or guiding goes on. The switch is greyed with the reason under it. At any other time, switching off the mount's port asks first. Dew heaters can always be changed.

**Settings > Power** has the same switches, one per row.

**When a switch does not take.** The switch shows what the computer's port really reads, never what was asked. If the computer refuses (for instance because the port's files do not belong to the group SkyCtl runs in), the switch stays off, a red line under the switches says why (*port 1 could not be switched: this computer does not let SkyCtl write its power files*) and the reason is in the log (`journalctl -u skyctl`, a line `power port dc1: ...`). On a SkyCtl OS box the files are given to the group `power` at boot and again whenever the system changes them; if you see this message, update the box (Nightbase's `99-nightbase-power.rules` and `nightbase-power permit` fix it, see its power notes) and report it. A port that never got a period (`period 0` in its files) is normal until it is switched on once.

## Names and uses

**Settings** (the gear), **Power**, the *12 V outputs* part. One list, on every screen (the deep-sky ones too): each row has the port's number, name and use, and its switch (a dew heater that is on also has its power slider). The switch acts at once, like the rail's. Tap the row (not the switch) to open that port's editor beside or below the list:

- **Name**: what the port is called everywhere.
- **Used for**: Mount, Camera, Dew heater, Other or None. It decides what is locked and what can be dimmed.

## After a reboot or a power cut

There is one control per port, on the rail and in Settings. Using it switches the port now **and** keeps that as the port's state for the next power-on: after a reboot or a power cut every port (and a dew heater's power) comes back as you last left it. There is no separate *At power-on* choice any more. The port is switched first; if the computer refuses, nothing is saved and the red line says why. If the port switched but the computer's power-on file could not be written, the line says so, and after a power cut that port will not come back as it is now. **Shut down** with *Switch the 12 V ports off first* switches the ports off without changing what they come back as: after the next power-up they are as you left them before the shut down.

If SkyCtl restarts or stops, the ports stay as they are.
