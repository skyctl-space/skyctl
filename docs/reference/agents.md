# Monitoring and debugging with an agent

A SkyCtl Pi describes its own API in a machine-readable way, and a small MCP server turns that description into tools an AI agent (Claude Code, Claude Desktop, any MCP client) can use to **watch a session and find out what went wrong**, without being able to touch the equipment unless you allow it.

## What the Pi publishes

- `GET /api/openapi.json`: an OpenAPI 3.1 description of every route, the full `Status` object (generated from the Rust types, with their doc comments), and **a safety tag on every operation**. A copy is in the repository: [openapi.json](openapi.json). A browsable page is at `/api/docs`. The routes are listed in the [HTTP API](api.md) page too.
- The safety tags: **read** (never changes anything), **debug** (read-only diagnostics; a debug snapshot only writes a file into the logs), **settings** (changes a configuration that can be changed back and interrupts nothing: the site, an optical setup, a profile, a buffer size), **session** (starts, stops or interrupts something: a recording, tracking, a connection, the camera or the drive, the live exposure), **moves** (moves the mount or the focuser, changes where the mount believes it points (a sync), or switches the camera's cooler), **destructive** (deletes files, arms a power-off of the Pi) and **test** (simulator hooks).

To use SkyCtl from Claude in everyday words, install the connector instead: [SkyCtl in Claude](../guide/claude.md). It is the same server with a short, curated tool list (`--connector`, [ADR 0097](../adr/0097-the-claude-connector-is-a-local-server-in-a-plugin.md)). This page is about the full server, for debugging.

## The MCP server

`scripts/skyctl-mcp.py` (Python 3, nothing to install) speaks MCP over stdio. It reads the Pi's API description when it starts and offers **one tool per operation**, so a route added to the recorder shows up after the next start. Run it on a laptop (it needs to reach the Pi), or on the Pi itself.

```sh
# Claude Code
claude mcp add skyctl -- python3 /path/to/skyctl/scripts/skyctl-mcp.py \
    --url http://astropi.local:8080
```

`--url` is the Pi's plain http address. For an `https://` address (the Secure address or the Tailscale address) `--ca` names a certificate file to trust and `--insecure` skips the check.

**By default it offers only `read` and `debug` tools:** the agent can look at everything and change nothing. To offer more, say so on purpose:

```sh
... --allow settings           # configuration only: tune a session, cannot stop one
... --allow settings,session   # and recordings, tracking, connections (--allow control means these two)
... --allow moves              # the mount, the focuser, a sync, the cooler
... --allow destructive        # deleting files, arming a power-off
```

A tool that is not offered cannot be called. The stops of the mount, the guiding and the focuser come with `moves`, whatever their own tag. Every tool says its tag in its description and carries MCP's `readOnlyHint` and `destructiveHint`, so a client can ask you before it runs a `moves` or `destructive` one. The server asks as well, through MCP elicitation, and **refuses `moves` and `destructive` operations when the client cannot show a question** ([ADR 0097](../adr/0097-the-claude-connector-is-a-local-server-in-a-plugin.md)); a stop never waits. **With anything beyond read and debug allowed, and a Pi that is not on the same computer, a token is required** (the server refuses to start otherwise): make one in Settings, Security, For scripts and the MCP server ([Passwords, devices and roles](../guide/passwords-and-devices.md)), and give it to the server with `--token-file` or the `SKYCTL_TOKEN` environment variable (not on the command line, where other users can read it). The Pi's password (`--password-file`, `SKYCTL_PASSWORD`) still works for one more release. This is a LAN service: do not expose it to the internet.

Resources the agent can read at once: `skyctl://status`, `skyctl://events`, `skyctl://mount` (every command sent to the mount and its answer), `skyctl://state`, `skyctl://openapi`. Prompts: *why did the recording stop*, *is guiding holding*, *what did the mount do*.

## What to look at first

When a session went wrong, the agent should read, in this order:

1. **`GET /api/status`**: `error` and `notices` say what the recorder itself complains about; `capture.state`, `capture.dropped`, `capture.frames_lost`, `capture.disk_mb_s` and `capture.buffer_queued` the recording and whether the drive keeps up; `camera.fps`, `camera.temperature_c` and `camera.usb` the camera; `mount` (tracking, slewing, the link); `guiding.state`, `guiding.error_px`, `guiding.held`, `guiding.dead_reckoning` and `tracking.lost`; `eclipse` and `occluder` during an eclipse.
2. **`GET /api/debug/events`**: the recorder's own log of what happened and when (`capture_start`, `capture_end`, `tracking_lost`, `guiding_start`, `guiding_stop`, camera errors, a mount that stopped answering, the power-off phases).
3. **`GET /api/debug/mount`**: every mount command and its answer with times, for a mount that did something nobody asked for.
4. **`GET /api/debug/state`** and **`GET /api/debug/logs`** (then `/files/<path>` for a day's logs): the engine's internal state and the logs on the capture drive.
5. For the USB trouble that the 533 and its hub have shown: the kernel log on the Pi (`journalctl -k`) is not an API call; see [Debugging](debugging.md).

Do not change anything while a recording runs, and do not call a `moves` tool unless a person is watching the equipment.

## What this is not

It does not give an agent a way around the safety of the equipment: the Pi's own refusals (no moves while a recording runs, no Go to below the horizon, a mount that is parked) apply to every caller. The full server is tested against a mock Pi that serves the committed description; the connector is also tested against the simulators and with Claude Code, not with real equipment.
