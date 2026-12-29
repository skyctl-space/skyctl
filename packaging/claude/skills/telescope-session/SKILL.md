---
name: telescope-session
description: Check on, diagnose, plan or run an imaging session with SkyCtl. Use when the user asks about their telescope, mount, guiding, focus, a recording that stopped, dropped frames, what to image tonight, or an observing plan, and the SkyCtl tools are available.
---

# Telescope session with SkyCtl

The SkyCtl tools come from a server on the user's own computer. In a chat on the web or a phone they are absent: say that this needs Claude Code or the Claude desktop app with the SkyCtl extension.

## Check on a session

1. `get_status`. `error` and `notices` are SkyCtl's own complaints, so report them first.
2. Recording: `capture.state`, `dropped`, `frames_lost`. Guiding: `guiding.state`, `error_px`. Mount: tracking, slewing, park.
3. `get_camera_picture` when the question is about the view, framing, cloud or focus.

Answer in a sentence or two, then the numbers that support it.

## Find out why something stopped

1. `get_status`, then `list_recent_events`. Look for the end of the recording and what came just before: target lost, camera error, mount not answering, full drive, dropped frames.
2. `get_mount_log` only when the mount did something unexpected.
3. Say what happened, when, and what to do about it. Separate what the log says from what you infer. If the log does not explain it, say so.

This needs only read tools.

## Plan a night

1. `get_night_times` for the dark window and the Moon, `list_tonight_targets` for candidates. Both need the observing site saved in SkyCtl.
2. For a saved plan, `check_plan` gives the timeline and what does not fit. Its times for centring, focusing and flips are estimates.
3. `get_plan_progress` shows which targets still need time.

## Act

- State what will happen before calling a tool that changes something, and look at `get_status` first. A recording in progress is worth more than a quick answer.
- Before the telescope moves: the user has asked for this move, and has said the telescope is free to move. For the Sun, they have also said that a solar filter is fitted. `check_go_to` tells whether a target is possible without moving.
- A move takes time. Read `get_status` until `goto` ends, then report where it landed.
- When anything looks wrong during a move, `stop_mount` first and explain afterwards.
- When SkyCtl refuses, pass on its reason. A refusal protects the equipment, so look for what caused it, not for another tool that gets the same result.
- `delete_recording` cannot be undone. Name the exact path and size, and wait for a yes.
