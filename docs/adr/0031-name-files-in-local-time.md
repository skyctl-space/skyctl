# 0031. Name files in local time

- Status: Accepted (simulators and unit tests)
- Date: 2026-12-08
- Supersedes: the naming part of [0009](0009-capture-formats-and-flats.md) (`<UTC date>/<kind>_<UTC time>`) and the UTC names in [0024](0024-file-layout-and-calibration-catalog.md)

## Context

Day folders were the UTC date and names ended in `Z`: a recording made at 10:09 on the Pi (America/Costa_Rica, UTC-6) was `2026-12-08/.../burst_160901Z_...ser`, and an evening session (20:00 to 23:00 local) split into two day folders at 18:00 local. The owner reads the folders by the clock on the wall.

## Decision

1. **Names are local, metadata is UTC.** The day folder is the local calendar date and the time in a name is the local time, `HHMMSS`, with no offset marker and no `Z`. Everything inside a file stays UTC: SER header timestamps, FITS `DATE-OBS`, `written_utc` and `start_utc` in notes and the catalog, the `t` of the JSON log lines. Programs that read the files see no change.
2. **One helper**: `layout::local_stamp(&DateTime<Tz>) -> (date, time)` (and `local_stamp_now()`), built on chrono's `Local`. It names recordings, bursts, lanes, snapshots, single frames, darks and flats, the session log (`session_<time>`), the always-on log folders (`logs/<date>/events.jsonl`, `mount.jsonl`, `stack.jsonl`), the lost-frame and key-frame notes (`<kind>_<HHMMSSmmm>`), and the log pruning's "today". A stack is named after its recording (`stack_<recording stem>.fits`) and goes where it did; nothing there changed.
3. **The day is fixed at the start.** The folder and name are made when the recording starts; a recording that crosses midnight stays in its start folder.
4. **Which timezone.** The system's (`TZ` or `/etc/localtime`), through `Local`. A Pi with no timezone set is on UTC, and its names are UTC digits without the `Z`; the docs tell the owner to set it (`timedatectl set-timezone`). The software does not guess a zone from the site.
5. **Daylight saving.** Spring forward leaves a gap that nothing is named in. When the clock goes back, the same hour comes twice, so a second can come round again an hour later. Until now a repeated name would have overwritten the first file (names had no collision check; UTC never repeats). `layout::free_time` checks the folder before a new recording, calibration frame or dark is named, and gives the time a suffix, `013000-2`, `013000-3`, when `<kind>_<time>[_name]` is already there (also as the start of another name followed by `_` or `.`). The metadata keeps the real order.
6. **Old and new side by side.** Old names end in `Z` (UTC) and are never renamed, moved or rewritten; the `Z` is how the two are told apart. On the server nothing parses a time out of a name: the catalog orders recordings by `start_utc` of their notes (it used to sort file names; fixed here) and the folder listing by modification time; the stacker works on paths and the manifest; calibration choice uses the `written` time of the note. The browser reads names in two places: the file manager explains an old name (`named in UTC: 10:00:00 UTC` with the device-zone time), a new name needs no explanation and gets none; and when a folder holds both kinds, its files are ordered by file time instead of by name, because 16:09 UTC and 10:09 local would otherwise interleave wrongly. A UTC-dated folder and a local-dated folder of the same name (the day of the change) are one folder and may hold both.
7. The old "UTC date" label on day folders in the file manager is dropped: a folder name no longer says which clock it is on, and the files in it do.

## Alternatives considered

- A marker for local time (`-0600`, `L`) — the owner chose none; the `Z` on old names already marks the old ones.
- Keep UTC names and only show local time in the UI — does not help in a file manager, a shell or on the stick.
- Rename old files — never: raw data is the product and other tools and notes may point at the names.
- A fixed zone from the site longitude — wrong around zone borders and DST; the system zone is what the Pi's clock shows.

## Consequences

- After a deploy the next recording goes in a folder with today's local date and has no `Z`; existing folders and files are untouched.
- The same session can now be in two folders with one date (a UTC-dated old one and a local-dated new one) the day of the deploy.
- Names depend on the machine's zone: moving the drive between machines in different zones is fine (nothing reads names), changing the Pi's zone mid-session changes the clock the names use.
- Tests pass a zone in (`chrono-tz` in the tests) so they do not depend on the runner's `TZ`.
