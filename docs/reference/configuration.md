# Configuration

## Where things are

| | |
|---|---|
| Web UI | `http://<pi-name>.local/` (port 80; `:8080` works too). Plain HTTP; a trusted `https://` name can be added in Settings > Secure address, and remote access through Tailscale in Settings > Remote access |
| Service | `systemctl status skyctl`; log: `journalctl -u skyctl -f` |
| Environment file | `/etc/default/skyctl` |
| Program | `/opt/skyctl` |
| Captures | `/var/lib/skyctl/captures`, or the drive you choose in Settings > Storage |
| Saved settings | `/var/lib/skyctl/skyctl.json` (site, optics and optical setups, profile, flats and darks, guiding, colour, coronagraph, storage, startup, UI layout) |
| Stacker settings | `/var/lib/skyctl/stack.json` and `stack-status.json`, see [Stacking](../guide/stacking.md) |
| Logs | `/var/lib/skyctl/logs/<date>/` (events, mount) and `logs/<date>/` on the capture drive, see [Debugging](debugging.md) |
| Capture folder on a drive | `<drive>/skyctl`; a drive that already holds a `rustflare` folder (made before the program was renamed) keeps using it, as it is | <!-- rustflare-legacy -->

## On Windows

The [Windows app](../guide/windows.md) has no environment file and no service: it starts the server itself. Settings (`skyctl.json`), `server.log`, `stacker.log` and the logs are in `%LOCALAPPDATA%\app.skyctl.desktop`; recordings go to `Pictures\SkyCtl` unless you choose another folder. The paths in the table above and the helper commands below are Linux only. The `SKYCTL_*` names that pick a serial port (for example `SKYCTL_QHY_CFW3_PORT`) are read from your Windows environment variables.

## On macOS

The [macOS app](../guide/macos.md) has no environment file and no service: it starts the server itself. Settings (`skyctl.json`), `server.log`, `stacker.log` and the logs are in `~/Library/Application Support/app.skyctl.desktop`; recordings go to `Pictures/SkyCtl` unless you choose another folder. The paths in the table above and the helper commands below are Linux only.

## The environment file

`/etc/default/skyctl` is read by the service. Restart after editing: `sudo systemctl restart skyctl`. A package upgrade keeps your edits.

| Variable | Meaning |
|---|---|
| `SKYCTL_BIND` | Address and port for plain HTTP. Not set (the default): port 80 and port 8080 on all interfaces, port 80 only if it can be bound (else 8080 alone, with a `port_fallback` line in the log and the journal). Set: ONLY that address |
| `SKYCTL_DEEPSKY` | `1` shows the deep-sky screen and offers the Deep sky mode (Settings > Computer). Any other value, or none, leaves it off |
| `SKYCTL_FLEET` | `1` turns on the fleet (several computers seen from one page, [ADR 0093](../adr/0093-a-fleet-of-independent-boxes-seen-from-one-page.md)): set it on every computer that takes part. Not released; tested on simulators only |
| `SKYCTL_SECURE_BIND` | The address and port of the [Secure address](../guide/secure-address.md) listener (such as `0.0.0.0:443`), or `off` for none. Not set: port 443, or 8443 when 443 is taken |
| `SKYCTL_REMOTE_BIND` | The loopback address and port of the listener that remote access (Tailscale) goes through, or `off`; see [Remote access](../guide/remote-access.md) |
| `SKYCTL_DATA_DIR` | Default capture folder on the SD card. A drive chosen in the UI takes precedence |
| `SKYCTL_PASSWORD` | A password to import ONCE as the computer's password (it is hashed into `auth.json`; delete the line afterwards: the variable is ignored from then on). Passwords are set and changed in Settings, Security ([API](api.md#security-passwords-sessions-devices-tokens)). On a plain http page the password is not encrypted: use it on a network you trust |
| `SKYCTL_STATE_DIR` | The folder of `auth.json` (password, sessions, tokens), `reset-code.json` and `audit/` (default: the folder of the settings file, `/var/lib/skyctl`) |
| `SKYCTL_ALLOWED_HOSTS` | More host names the computer answers to, comma separated (it answers to its own name, `<name>.local`, `localhost` and any IP address; any other `Host` is refused: DNS rebinding) |
| `SKYCTL_TEST_NO_REMINDER` | `1` on the browser tests' default server only: an open computer says `reminder: false`, so the "No password" chip stays away |
| `SKYCTL_CONFIG`, `SKYCTL_WEB_DIR` | The settings file and the folder of the web UI (the service runs in `/var/lib/skyctl`, so the default `skyctl.json` lands there; the package sets the web folder) |

### Names from before the rename

The program was called RustFlare up to version 0.24 and its settings began with `RUSTFLARE_`. Since version 0.27 those names are not read at all, and neither is `/etc/default/rustflare`: use the `SKYCTL_` name. (The package of 0.25 and 0.26 had already copied the lines of an edited `/etc/default/rustflare` to `/etc/default/skyctl`.) See [Updating](../guide/updating.md#coming-from-rustflare-024-or-older). <!-- rustflare-legacy -->

## Helper commands

| Command | Purpose |
|---|---|
| `skyctl-user` | Show or change the login the service runs as (`sudo skyctl-user <login>`). It matters because drives auto-mounted for a login are writable only by that login |
