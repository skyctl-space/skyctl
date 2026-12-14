# 0054. An event journal with a position, so a client that was away can catch up

- Status: Accepted (simulators, unit tests and a browser test with a cut WebSocket only; not run through a real tunnel or a real long disconnect)
- Date: 2026-12-14
- Refines: [0004](0004-engine-actor-and-transport.md) (one engine thread, status through the watch channel), [0022](0022-fixed-view-and-overlay-chips.md) (nothing that comes and goes moves the controls), [0052](0052-no-device-call-may-block-the-engine-without-a-deadline.md) (a status that says how old it is)
- Number: 0053 is taken by the open translation pull request (#445); this is the next free one.

## Context

The owner plans a remote observatory: the page may sit behind a tunnel, lose its connection for minutes or hours, and come back. The page then has the latest status, which is right, but it does not know what happened while it was away: a mount that stopped tracking, a notice that was raised and acknowledged on another screen, a flip that finished, a USB drop. The events are written to `events.jsonl` on the capture drive, but only that: they have no position, so a client cannot say "give me what I missed". The notices list is the last 50 until someone acknowledges them, which is not a log either.

## Decision

There are two channels, and they stay separate.

1. **The status** is a snapshot. The latest value wins, it is never stale in the sense of "replay": a client that reads one message knows the state. This does not change. The first text message on the WebSocket is still the status, existing clients are not affected, and the 140 ms throttle stays.
2. **The journal** is what happened: events in order, each with a `seq` that grows by one. It is the other half of a catch-up: status for what is true now, journal for what happened on the way.

### What is journalled

`Engine::event(kind, detail)` is the single choke point (about 130 call sites already, and `Engine::notice` calls it, so every notice is an event). It gives the line its `seq` and the server `epoch`, keeps a copy in the ring and writes the line to `events.jsonl` as before. The on-disk format is unchanged except for the two added keys, `seq` and `epoch`.

Added because the mount changed them with no event of ours behind them (cheap, in `poll_mount` and `check_link`): `mount_tracking_changed` (on or off, and whether it was ours), `mount_slew_finished`, `mount_home_changed`, `mount_link_lost` (the USB or serial link and the Bluetooth link; `mount_reconnected` existed). The pier side is not journalled: the mount state has no pier side to read (ADR 0037).

### The ring and the long memory

The journal keeps the last `RING_EVENTS` (2000) events in memory (`crates/server/src/journal.rs`). The long memory is `events.jsonl` on the capture drive (20 MB a day, 14 days), readable with `GET /api/debug/events`; its lines carry the same `seq`. A client that asks for events the ring no longer holds is told so (below); it is never given a silently shorter answer.

### The envelope

An event is `{"type":"event","v":1,"seq":N,"epoch":"...","t":"<UTC, ms>","event":"<name>","severity":"info|warn|error","detail":{...}, ...}`: the same keys as the line in `events.jsonl` (`event`, `t`, `detail` and the context fields are unchanged) plus `v` (the envelope version), `seq`, `epoch` and `severity`. `severity` is `error` or `warn` for a notice of that level, `warn` for the names that say something went wrong (`lost`, `unconfirmed`, `stalled`, `trouble`, ...) and `info` otherwise. Clients ignore keys and event names they do not know.

**Reserved, absent for now:** `actor` (who caused it: local, a session, a token, the system), `request_id`, `client_id` and `audience` (who may see it). Until roles exist every client is an admin and sees everything; when they do, the default `audience` of an event is admin only, and an event is shown to a lower role only when it is marked for it. **An IP address or a user agent never goes into the journal** (observers will read it).

### Resume by `since`

- **`GET /api/events?since=<seq>&limit=<n>&epoch=<id>`** (tag `read`, not `debug`): `{box_id, epoch, head, more, events, gap}`. The events with `seq` above `since`, oldest first, at most `limit` (default 200, at most 2000). `more` says to ask again with the last seq returned. `gap` is null, or the gap object below. **A wrong or old `epoch` is a normal 200 answer** with a gap whose reason is `epoch_changed` and the events from the start of this run's ring, never an error status.
- **The WebSocket is opt-in.** Today's socket sends the bare status (no `type` field) and the page treats every message as a status, so any other message pushed unasked would break every page already open and every saved Home Screen app. Therefore the server sends nothing but the bare status until the client sends `{"type":"hello","resume":{"epoch":"<id>","since":<seq>}}` (`resume` is optional: without it the client gets the live events only, from now on). The server answers `{"type":"welcome","proto":1,"box_id":"b_...","epoch":"e_...","head":N,"server_time_unix_ms":...,"role":"admin"}`, then the events after `since` as `{"type":"event",...}` messages and each new one as it happens, and `{"type":"gap",...}` when events were lost. `role` is always `admin` for now: a reserved field. A client that never says hello, and an old page, get exactly the stream they always got. The status itself stays a bare status snapshot after a hello (the first text message is still the status): a message is told apart by `type` (a status has none).
- **The hello carries no secret.** Authentication, when it comes, happens when the socket connects, so the hello does not change.
- **The status** gains `event_head` (the last seq), `epoch` and `server_time_unix_ms`, set by the HTTP side like `engine_stalled_s`, so they work with the engine frozen.

### Gaps, only when explicit

A gap is `{"type":"gap","epoch","from","to","lost","reason","long_memory"}` (over HTTP the same object is the `gap` key of the answer): events `from` to `to` are not coming. `reason` is `aged_out` (the ring no longer holds them: they are in `events.jsonl`), `epoch_changed` (the server restarted: the client's position means nothing) or `dropped` (more than the per-second cap was not sent; they are still in the ring and in `GET /api/events`). An unknown reason is treated as `aged_out`. **Only an explicit `gap` message means events were missed.** A client must not infer a gap from a jump in `seq`: when roles exist, an observer will not be sent some events and the numbers will skip.

### The epoch, the box id and seq

`epoch` is an **opaque string**, compared for equality only (never parsed, ordered or shown): a new one is made each time the server starts, because `seq` starts again at 1. `seq` is counted per box and per epoch, one counter for the whole journal. When the epoch in a hello or in `GET /api/events` is not the server's, the client gets a gap with `epoch_changed` and then this run's events from the first one: it clears its position, says the server restarted and lists what this run has recorded. `box_id` is a random id made the first time the server starts and kept in the settings file (`box_id`): it is not a serial number and not the host name; it is in the welcome and in `GET /api/events` and not on every event (a dashboard that merges several boxes adds it itself).

### Limits

- **Per event**: at most 4096 bytes of JSON; a bigger `detail` is replaced by `{"truncated": true, "bytes": n}` in the journal. The disk line keeps it whole.
- **Per second**: a WebSocket client is sent at most 50 events a second (`WS_EVENTS_PER_SECOND`); events are not throttled like the status, but a flood is capped. The events not sent are named in a gap with reason `dropped`.
- **Memory**: the ring is 2000 events of at most 4 KiB.

### Privacy

The events already avoid coordinates and serial numbers; the journal keeps it so. As a second lock, the journal copy of an event drops the keys `latitude`, `longitude`, `longitude_east`, `lat`, `lon`, `serial`, `serial_number`, `address`, `bluetooth_address`, `token` and `password` at any depth (the mount's site and time sync event writes the site into the disk line; the journal does not carry it). A new event must not carry private data in `detail`.

### The disk is not an audit log

`events.jsonl` is the long memory of what the machine did, written through a queue that **drops a line when it is full** (the capture must never wait for a log), capped at 20 MB a day. That is right for operations and wrong for security. Security events (a login that failed, a password set, a token made or revoked, remote access switched on) will need a **separate audit log** with its own store, sequence and retention, which never drops a line, is read by an admin only and may keep what the journal must not (the source address). It is a later change; this wire format already leaves room for it (`type`, `actor`, `audience`, a second epoch and seq space) and the journal must not be described as an audit trail.

### On the page

`useStatus` keeps the last `(epoch, seq)` (in memory and in `sessionStorage`), sends `hello` (with `resume` when it holds a position) when the socket opens, and exposes the events it received for positions up to the `head` of the welcome after a reconnect as the ones missed. They are shown where a message about the setup belongs: the **status bar** (ADR 0022: a chip is about the picture, a message is about the setup and the events are a record, not something about the frame), as "While you were away: N events", with up to 8 of them in plain words in the long form, "and N more", a link to the full list (`/api/events`) and a Dismiss. Events that are not worth a line (most of the 130 are for debugging) are counted in "and N more", not listed. The words are keys (`journal.*` in `en.json`, [ADR 0053](0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)); the event names themselves (`mount_link_lost`) are the API and stay English, and a `notice` event shows the notice's own text.

The page also says when the link is gone, calmly and without moving anything: from the moment the socket is closed, or has been silent for 5 s (the server sends the status at least once a second, and a tunnel can hold a dead socket open), the picture, the panel and the tabs are dimmed (`opacity` only, no layout change) and a status-bar message says how old the values are. The server's clock (`server_time_unix_ms`) is used only to notice a jump of more than 5 s between two messages; the age is measured on the page's own monotonic clock.

## What is not in this change

Authentication, tunnels, delta compression of the status and compression of the socket are a separate research. **The transport contract above must not depend on any of them**: it is JSON over the same HTTP and WebSocket, a message is complete in itself, a client can use the REST route alone, and nothing here requires a particular proxy, header or encoding. When a delta format for the status is chosen, the journal stays as it is.

## Consequences

- A page, an agent or a script can ask what happened since a position, over HTTP, without reading the whole state or the log files.
- The seq on the disk lines lets the long memory and the ring be joined.
- Not tested: a real tunnel, a disconnect of hours, a ring that wraps under a real recording.
