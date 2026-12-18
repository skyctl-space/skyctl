# 32. Messages live in the status bar, live state on the recording bar

Amended by [ADR 0078](0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) (2026-12-18): the bar is 58 px in every state, the Record tab leads with *This recording* (only what the bar and the vitals do not say; the plan is locked with its reason) and the status bar says one session sentence with no countdowns; the rest of this decision stands.

Date: 2026-12-08. Status: accepted (browser tests on the simulators only; not yet judged in sunlight on a tablet). Amends [ADR 0022](0022-fixed-view-and-overlay-chips.md).

## Context

The Record tab carried a progress card, the RAM buffer sentence, the file path, a Saved line, Pause and Stop, and several paragraphs of warnings (USB 3 drive, FAT32, SD card, stacker). They duplicated the recording bar under the picture, moved the controls when they came and went, and buried the one thing a user had to read. See [the proposal](../project/proposal-record-tab.md) and [the review](../project/2026-12-08-record-tab-critique.md).

## Decision

1. **The recording bar is on every tab, the Record tab included.** Pause, Resume, Stop and End recording (of a paused recording) live only there. The Record tab is setup only; while a recording runs its form is locked, with one line saying why.
2. **Stop asks first, on the bar** (*Stop recording?*, **Keep recording** is the default and the bar goes back to it after 8 s). Pause and Resume do not ask. A stop that is still being carried out (frames in the RAM buffer, stacks queued) is shown on the bar from the status field `capture.stopping`; the UI treats an absent field as "not stopping".
3. **Warnings and advice are short messages in the status bar** (`web/src/messages.ts`): an `id`, a severity (`bad`, `warn`, `info`), a text of about 40 characters, an optional longer `detail` and one `action`, and a `sig` for the condition. A dismissed message stays dismissed (`localStorage`) while its id and sig are unchanged, and is forgotten when its condition ends. Chips on the picture stay for what you are looking at (clipping, no Sun, parked, calibrating) and for automatic actions that can be cancelled.
4. **Tabs carry controls, labels and one-word states**, not paragraphs. The plan line on the Record tab names the one problem that matters.

## Consequences

Information messages about the drive (FAT32, SD card) show only while the Record tab is open, so a test or a user who never records does not see them on every tab. The API is unchanged; messages are derived in the client from the status and the storage state.

Update 2026-12-08: the message *USB 3 drive: use a USB 2 port* (a prediction from how the ports were used) is gone, by the owner's decision: on his Pi 5 a camera and a drive on the two different USB 3 controllers ran 5 hours with no trouble. The bar now says *USB trouble: ...* (id `usb.trouble`, warn) only after trouble was seen: a camera that stopped answering or a capture drive that vanished or failed a write while recording, counted in `status.usb_trouble`.
