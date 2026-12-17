# 0073. The deep-sky UI is designed in tracked documents before it is built

- Status: Accepted
- Date: 2026-12-17

## Context

The deep-sky UI is large (seven workspaces, 45 panels, a sequencer) and several agents build it. The design lived in working drafts outside the repository and on a private design canvas, parts of which later decisions replaced. An agent without them improvises, and the screen ends up with gaps and inconsistencies.

## Decision

The design is kept in [docs/project/deep-sky/](../project/deep-sky/README.md), and that folder is what is built from. Every panel is listed in `panels.md` with its place, frame, release, status and missing backend, including the ones built later, and a test keeps the panel registry and that list in step. A change to the design is the owner's decision, written there with its date; contradictions and gaps are listed as open and not filled by whoever finds them.

The owner's decisions recorded with this ADR: density B (36 px drawn, 44 px hit on touch); iPad and laptop are the targets and the phone shows status and the rescue actions only, while the solar UI stays phone first; multistar guiding shows the marked stars and a count; Park and Send home are separate and the box keeps a park position for a mount without one (#718); after a restart a run carries on only if nothing has to move, otherwise it waits for Resume; with all guide stars lost it keeps exposing and tags the frames unguided; the focused box reconnects by itself; our sequencer design is authoritative, with every NINA piece placed and the later ones shown as *Coming soon*; `SKYCTL_DEEPSKY` only gates the mode, which is built in its final form and chosen on first run.

Decided later the same day: a landscape tablet shows five open panels (not four); editing a running sequence applies at once with undo, without a draft; Pause finishes the current frame and keeps guiding; the first deep-sky release may ship unguided, with guiding shown as *Coming soon*.

## Alternatives considered

- Keep the canvas as the only specification: it is private, it holds superseded frames side by side with current ones, and it cannot be checked by a test.
- Write the design panel by panel as each is built: the unbuilt parts then have no place, which is where the inconsistencies came from.

## Consequences

A pull request that changes the deep-sky UI also updates the list. The documents can fall behind the canvas; the documents win until changed. The open items block the panels they concern until the owner answers.
