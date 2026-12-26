# 0095. The computer's 12 V outputs have their own owner thread, and the computer describes them

- Status: Accepted (simulator and a fake sysfs only; no hardware)
- Date: 2026-12-26

## Context

Some computers SkyCtl runs on have switched 12 V ports (the ZWO ASIAIR Plus under Nightbase: four, driven by the kernel's PWM). The mount, the camera or a dew heater hangs from them. A port switched off at the wrong time stops the mount or drops the camera in the middle of a night. The base system (Nightbase, `skyctl-space/nightbase`) knows nothing of SkyCtl: it describes the hardware in a file and exposes the ports the kernel's way.

The rule so far was "one engine thread owns the hardware". The ports are hardware, but neither camera nor mount, and the engine is being split (ADR 0068), so feature work stays out of it.

## Decision

- **The computer declares its ports** in a description file ([docs/reference/box.md](../reference/box.md)). Without the file, or with no ports in it, nothing changes anywhere: no rail button, no Settings section, no status field. SkyCtl has no pin numbers of its own.
- **A trait, `PowerOutputs`** (`skyctl-core`), with a driver for PWM channel folders in sysfs and a simulator (`SKYCTL_POWER_SIM=1`).
- **One thread, `powerout`, owns the outputs** and is the only writer. Requests go to it through a channel, as commands go to the engine. It reads the engine's status (and the night's runners) for its interlocks and never calls the engine. This is a second owner of hardware beside the engine, limited to hardware the engine never touches.
- **Interlocks are the server's.** A port used for the mount or the camera cannot be switched off (or given another use) while a recording, a meridian flip, a run, a slew or guiding goes on: 409 with the reason. Switching on is always allowed. A dew heater can always change. The page also asks before switching off the mount's port at any other time.
- **The kernel keeps the state.** A start, stop, crash or restart of SkyCtl writes nothing to a port.
- **What a port does at power-on is the base's**: all off unless set otherwise, applied by the base before SkyCtl runs. SkyCtl only reads and edits the base's file.
- Names and uses are SkyCtl's and are kept in its settings file.

## Consequences

- The interlock sees what the status says; a hand controller or another program moving the mount with nothing of ours active is seen only when the mount reports that it is slewing.
- Anything else on the computer may switch a port (the base's command line); SkyCtl reads the ports again every two seconds and shows what the kernel holds.
- The service account must be allowed to write the channels and the boot file; that is the integration package's job (`skyctl-on-nightbase`: the `power` group, and group write on the boot file, which Nightbase today leaves to root), not the SkyCtl package's, which must install on computers without that group.
- Not run on hardware. To check on the first unit: that software PWM holds a steady level at 100 %, that a disabled channel is low, and that the period the computer declares (10 ms) suits the heaters.
