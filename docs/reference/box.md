# The computer description and the power files

What SkyCtl uses from the operating system of a computer with 12 V ports ([ADR 0095](../adr/0095-power-outputs-have-their-own-owner-thread.md)). The contract is Nightbase's ([layer contract](https://github.com/skyctl-space/nightbase/blob/main/docs/layer-contract.md), [power](https://github.com/skyctl-space/nightbase/blob/main/docs/power.md)); this page says what SkyCtl takes of it. A computer without the description file has no power outputs in SkyCtl.

## `/usr/share/nightbase/box.json`

`SKYCTL_BOX_FILE` names another file. SkyCtl reads `schema_version` (1), `id` and, for each entry of `power_outputs`: `id`, `kind` (`pwm`; others are left out), `can_dim` and `period_ns`. Everything else is ignored.

## The port folders

`/run/nightbase/power/<id>`, the port's PWM channel. To switch on or dim, SkyCtl writes the computer's `period_ns`, a `duty_cycle` of the wanted part of it and `enable` 1; to switch off, `enable` 0 and `duty_cycle` 0. It reads the three files back every two seconds. Nothing is written when SkyCtl starts or stops.

## `/etc/nightbase/power/power.toml`

What each port does when the computer gets power, in the `[boot]` table: `"off"`, `"on"` or a percentage. SkyCtl changes only the port in hand and keeps the rest of the file, comments included. A heater set off keeps its power in SkyCtl's own settings. SkyCtl writes this table itself each time a port is switched (2027-01-02, ADR 0095 addendum): a port comes back as it was last left.

The real file is `/etc/nightbase/power/power.toml` (root:power 0664, in a setgid folder root:power 2775). SkyCtl writes a temporary file in that folder, sets mode 0664 and renames it over the file. `/etc/nightbase/power.toml` is a symlink to it: SkyCtl never replaces that link (a write that arrives through it goes to the real file). Where only the old path exists (an older Nightbase, a plain file) SkyCtl reads and writes that one instead.

## Permissions

The `skyctl` service user needs the `power` group (the integration package on Nightbase adds `SupplementaryGroups=power`), which Nightbase gives the port files. The `.deb` adds the `skyctl` user to the `power` group when the group exists (it never creates it). **The boot file and its folder must be writable by that group**; where it is not, the switches work and a change of the power-on state is refused with a message.
