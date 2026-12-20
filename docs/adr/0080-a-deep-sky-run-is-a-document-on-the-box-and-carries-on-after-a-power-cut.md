# 0080. A deep-sky run is a document on the box's disk and carries on after a power cut

- Status: Proposed
- Date: 2026-12-20
- Refines: [0034](0034-persistent-sequences.md) (for deep sky), [0057](0057-the-box-never-depends-on-a-connected-client.md), [0030](0030-confirm-our-own-stops-never-interfere.md) (what is "ours" across a restart)
- Design: [docs/project/deep-sky/persistent-run.md](../project/deep-sky/persistent-run.md); tests: [persistent-run-testing.md](../project/deep-sky/persistent-run-testing.md)

## Context

A night on a battery in a field loses power more often than an observatory PC. NINA does not resume a sequence after a crash or a power cut; resuming one is one of the things that should set SkyCtl apart. The owner decided on 2026-12-17 that after a restart or a power cut the run carries on by itself only if nothing has to move, otherwise it waits for Resume with no countdown, and the interrupted frame is not counted ([deep-sky README](../project/deep-sky/README.md) item 5). There was no design behind that rule.

What exists was made for the Sun. ADR 0034 keeps one recording in `sequence.plan` and resumes it within 15 minutes, at most 6 times an hour: a power cut at 2:00 with power back at 2:40 loses the rest of the night. The night plan runner (`crates/server/src/night.rs`) keeps its state in memory and "survives nothing". Worse, after a restart the engine's ADR 0034 path takes a night step again from its first frame, as a single take, with none of the night's rules (dawn, flip, altitude, dither); and a pad move held by a lease goes on if the server process dies, and the restarted engine leaves it alone because it no longer knows the move was its own. FITS frames are written with no sync.

## Decision

1. **A run is kept on the box's own disk**, in the state folder next to the settings (`/var/lib/skyctl/runs/<run>/`), never on the capture drive: the document as started and edited, an append-only run journal, and a snapshot. The journal is the truth (the state is what its lines say, in order); the snapshot is a shortcut. Every intention (a move, a node started, a Stop) is synced before it is acted on, every result (a frame accepted, a node ended) after; a frame is counted only when its file is synced on the drive and its line on the box's disk. Files are replaced whole (`write_durable`); a half-written last line is dropped; a damaged or newer file is kept untouched and not resumed.
2. **Every start runs a recovery prologue before anything else of the run**, with or without a page: it tells a user Stop, a pause, a service restart, a reboot, a crash and a power cut apart (the journal's last line and the boot id), stops a move of ours that the journal shows was left running, and checks the clock, the drives, the camera and its cooler, the wheel, the focuser, the rotator, the mount (link, clock, tracking, park, position, a plate solve) and the sky. It sends no move.
3. **It carries on by itself only when nothing has to move** (the owner's rule), and otherwise waits for Resume, which lists what will move and asks first. The decision per interrupted step kind is a table in the design, tested exhaustively. Once carried on, the run's own triggers run as the user wrote them, from the first accepted frame.
4. **The window is the run's night, not a number of minutes:** a run may be recovered until its own end (dawn at the plan's limit, its end time, its last target); a run whose night has ended is ended and nothing moves. A boot loop is stopped by a guard (3 resumes in a row with no frame accepted). ADR 0034's limits stay for the solar product.
5. **Safety:** after an interruption nothing moves by itself to get the run back: no Go to, slew, centre, flip, park, unpark, home, tracking on, rotator turn, cover or drive change, and no clock change. Every move after Resume is the server's own Go to (ADR 0070) with its Sun guard; with a clock that is not trusted, no Go to is offered.
6. **Persistence is part of the sequencer from its first pull request**, by the definition of done in the test plan; it is proven on simulators that model a power cut (devices that keep or lose their state, a box disk that keeps what was synced) and by crash points compiled only into test builds.

## Alternatives considered

- **Extend ADR 0034's `sequence.plan`** with the night's nodes: one recording's counter cannot hold a document's position, triggers and flip state, and its file is deleted when it cannot be read.
- **A snapshot only, no journal**: simpler, but a power cut between two snapshots loses which frames were accepted, and a damaged snapshot loses the run.
- **A database (SQLite) for the run**: durable and queryable, but a dependency and a file format for what is an append-only log and one small file; the Review can still import the journal later.
- **Resume everything by itself after a countdown**, as ADR 0034 does for the Sun: the owner decided against it for anything that moves the mount at night with nobody there.
- **A fixed window in hours** instead of the night: easy to explain, but it loses a night to one long outage, and the night's own end already bounds it.

## Consequences

A power cut costs the gap and the frame in progress when nothing has to move; otherwise it costs the wait for a person, and the camera is cooled again meanwhile. Every frame and every move costs one small sync on the box's disk (milliseconds; grouped for frames shorter than 10 s). The sequencer's pull requests are larger by their persistence and crash tests. The simulators gain a rig that outlives the engine and a power-cut fault. Not verified on any real device: what a mount, a camera, a wheel and a focuser keep after a power cut, whether a pad move stops by itself when the computer dies, how an SD card and a capture drive behave after a cut, and the box's clock with no internet are hardware-checklist items. The questions in the design (what counts as a move, orphan frames, cooling while waiting, tracking off at the flip limit, stopping our own moves, Resume from a phone, an untrusted clock, a paused run, the interim fix of the night runner, a failing box disk) are the owner's.
