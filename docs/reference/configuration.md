# Configuration

## Where things are

| | |
|---|---|
| Web UI | `http://<pi-name>.local:8080/` (plain HTTP only) |
| Service | `systemctl status skyctl`; log: `journalctl -u skyctl -f` |
| Environment file | `/etc/default/skyctl` |
| Program | `/opt/skyctl` |
| Captures | `/var/lib/skyctl/captures`, or the drive you choose in Settings > Storage |
| Saved settings | `/var/lib/skyctl/skyctl.json` (site, optics and optical setups, profile, flats and darks, guiding, colour, coronagraph, storage, startup, UI layout) |
| Stacker settings | `/var/lib/skyctl/stack.json` and `stack-status.json`, see [Stacking](../guide/stacking.md) |
| Logs | `/var/lib/skyctl/logs/<date>/` (events, mount) and `logs/<date>/` on the capture drive, see [Debugging](debugging.md) |

## The environment file

`/etc/default/skyctl` is read by the service. Restart after editing: `sudo systemctl restart skyctl`. A package upgrade keeps your edits.

| Variable | Meaning |
|---|---|
| `SKYCTL_BIND` | Address and port for plain HTTP (default `0.0.0.0:8080`) |
| `SKYCTL_DATA_DIR` | Default capture folder on the SD card. A drive chosen in the UI takes precedence |
| `SKYCTL_PASSWORD` | Password for the UI and API (HTTP Basic, any user name). On a plain http page the password is not encrypted: use it on a network you trust |
| `SKYCTL_CONFIG`, `SKYCTL_WEB_DIR` | The settings file and the folder of the web UI (the service runs in `/var/lib/skyctl`, so the default `skyctl.json` lands there; the package sets the web folder) |

## Helper commands

| Command | Purpose |
|---|---|
| `skyctl-hotspot` | Wi-Fi hotspot, see [Field networking](../guide/hotspot.md) |
| `skyctl-user` | Show or change the login the service runs as (`sudo skyctl-user <login>`). It matters because drives auto-mounted for a login are writable only by that login |
