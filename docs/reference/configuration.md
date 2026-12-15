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
| Capture folder on a drive | `<drive>/skyctl`; a drive that already holds a `rustflare` folder (made before the program was renamed) keeps using it, as it is | <!-- rustflare-legacy -->

## The environment file

`/etc/default/skyctl` is read by the service. Restart after editing: `sudo systemctl restart skyctl`. A package upgrade keeps your edits.

| Variable | Meaning |
|---|---|
| `SKYCTL_BIND` | Address and port for plain HTTP. Not set (the default): port 80 and port 8080 on all interfaces, port 80 only if it can be bound (else 8080 alone, with a `port_fallback` line in the log and the journal). Set: ONLY that address |
| `SKYCTL_DATA_DIR` | Default capture folder on the SD card. A drive chosen in the UI takes precedence |
| `SKYCTL_PASSWORD` | A password to import ONCE as the box's password (it is hashed into `auth.json`; delete the line afterwards: the variable is ignored from then on). Passwords are set and changed in Settings, Security ([API](api.md#security-passwords-sessions-devices-tokens)). On a plain http page the password is not encrypted: use it on a network you trust |
| `SKYCTL_STATE_DIR` | The folder of `auth.json` (password, sessions, tokens), `reset-code.json` and `audit/` (default: the folder of the settings file, `/var/lib/skyctl`) |
| `SKYCTL_ALLOWED_HOSTS` | More host names the box answers to, comma separated (it answers to its own name, `<name>.local`, `localhost` and any IP address; any other `Host` is refused: DNS rebinding) |
| `SKYCTL_TEST_NO_REMINDER` | `1` on the browser tests' default server only: an open box says `reminder: false`, so the "No password" chip stays away |
| `SKYCTL_CONFIG`, `SKYCTL_WEB_DIR` | The settings file and the folder of the web UI (the service runs in `/var/lib/skyctl`, so the default `skyctl.json` lands there; the package sets the web folder) |

### Names from before the rename

The program was called RustFlare up to version 0.24 and its settings began with `RUSTFLARE_`. Until version 0.27 every `RUSTFLARE_X` that has no `SKYCTL_X` still works: the program reads it as `SKYCTL_X`, writes one line in the log ("RUSTFLARE_BIND is deprecated, use SKYCTL_BIND (supported until 0.27)") and shows one notice in the status bar. When both are set, the `SKYCTL_` one wins. The package copies the lines of an edited `/etc/default/rustflare` to `/etc/default/skyctl` under the new names, and keeps the old file as `/etc/default/rustflare.migrated-to-skyctl`. The settings file `rustflare.json` is copied to `skyctl.json` on the first start (the old file stays, so going back to the old package finds it). See [Updating](../guide/updating.md#moving-from-rustflare). <!-- rustflare-legacy -->

## Helper commands

| Command | Purpose |
|---|---|
| `skyctl-hotspot` | Wi-Fi hotspot, see [Field networking](../guide/hotspot.md) |
| `skyctl-user` | Show or change the login the service runs as (`sudo skyctl-user <login>`). It matters because drives auto-mounted for a login are writable only by that login |
