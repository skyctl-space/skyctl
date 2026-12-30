# Solar and planetary: the design language

**Read [DESIGN.md](../../../DESIGN.md) first** (palette, type, badges, red theme). This page is the solar and planetary screen: `web/src/App.tsx`, `web/src/components/`, `web/src/sky/`. It **documents what exists and what the owner decided**; it restyles nothing. The full rules, the patterns with the component to copy, and the checklist are in [ui-guidelines.md](../ui-guidelines.md): this page is the short form and the differences from deep sky.

## Who and where

One person at a telescope in bright daylight (or at the Moon and planets at night), **mostly on an iPhone held in one hand and added to the Home Screen**, sometimes a tablet or a laptop. **The phone is the design size and the whole session is operated from it**: connect, frame, focus, track, record, stack. The desktop gets the same layout with more room. This is the difference from deep sky (iPad and laptop first, phone for status only), and why the two have separate guides (owner, 2026-12-22).

## The screen (as built, revamp of 2026-12-18)

```
header: mark, name, Online, camera | ? Files theme gear Hide controls
rail (left) | picture stage: chips top left, flip pill on top, vitals strip along the foot, floating cards
Start strip, 58 px in every state: Video / Still, Start (or the recording bar), Snap
tab panel (scrolls inside itself)
tabs: Camera  Focus  Aim  Track  Record  More
status bar: one line
```

On a wide screen the picture and rail are left, the tab panel and tabs right; on a phone in landscape the picture has the whole height, the tabs (icons only) and panel are a column at the right, and the Start strip, recording bar or STOP is at that column's foot. Anatomy, code and what each part holds: [ui-guidelines.md, Screen anatomy](../ui-guidelines.md#screen-anatomy).

## What it shares with deep sky (DESIGN.md)

The tokens and the three themes (night, day, strict red), the system font, the ember accent with one primary per region, state as a word or a shape (`ToneIcon`) beside its colour, greyed = shown with its reason under it, chips over the picture that never move a control, the fixed non-scrolling page ([ADR 0022](../../adr/0022-fixed-view-and-overlay-chips.md)), Settings as one modal from the gear ([ADR 0056](../../adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md)), 44 px taps, the 12 px floor, i18n keys for every text.

## What is its own (decided, do not align it to deep sky without the owner)

| Element | Rule | Code |
|---|---|---|
| Base size | Body 16 px (phone first); `--tap` 48 px; header icons 40 px at 480 px or less | `styles.css` |
| Rail and floating cards | Picture-time tools on the left rail; panels open as one floating card with a 40 px strip at its left edge (title, Close, drag handle). Rare items under **Tools** on a phone in portrait | `Rail.tsx`, `PictureCard.tsx` ([ADR 0029](../../adr/0029-rail-and-floating-cards.md), [0046](../../adr/0046-cards-float-over-the-page-with-a-left-handle.md)) |
| Tabs | Six tabs in the order of a session; each leads with its operational controls, set-once things in a closed **Setup** group | `*Tab.tsx` ([ADR 0078](../../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md)) |
| Vitals strip | Five fixed 44 px cells on the picture: Guide, Buffer, Drops, Free, Flip; a number watched is said here once | `Hud.tsx` |
| HUD widgets | Four only: guiding graph, histogram, focus score, mask size; drag anywhere | `Hud.tsx` (`HUD_ITEMS`) |
| Start strip | Video / Still (video IS the solar product), Start, Snap; while recording, the recording bar (Stop asks, then falls back after 8 s; Resume, End) | `StatusStrip.tsx` |
| Status bar | Idle: a session sentence ("Ready to record", "Recording", "Paused by you"); otherwise the worst message, Dismiss, the version | `StatusBar.tsx`, `messages.ts` |
| Device absent | A rail item for a device most setups lack is absent, not greyed (rotator, wheel, cover); Plate solve hidden on the Sun profiles | `Rail.tsx` ([ADR 0045](../../adr/0045-rotators.md), [0021](../../adr/0021-use-profiles.md)) |
| Moves | A mount move asks first in place (`.confirm`, red border, a named danger button); STOP (capitals) only for the mount, Stop for the recording | `AimTab.tsx` (`SendHome`) |
| Sections | Separated by space and a hairline, never nested cards; collapsed blocks are `Disclosure` with a one-line summary | `ui.tsx` (`Section`, `Disclosure`) |
| Version corner | The status bar's version is a button to Settings > Updates with one badge; on a portrait phone the badge stays visible and the message shortens first; in phone landscape the badge sits in the foot row after the gear | `StatusBar.tsx` ([ADR 0098](../../adr/0098-updates-go-back-pin-and-notes-from-the-app.md)) |
| Status bar notices | A server notice keeps the tone of its level; `ok` leaves once seen; a notice that ends a state clears the one that began it | `StatusBar.tsx` |
| Sky sheet | The sky as a full-screen layer at `#sky`, a bottom sheet over the map; the solar and planetary screens only (deep sky uses its map component) | `web/src/sky/` |

## State words (solar)

The same word everywhere for the same state (DESIGN.md, State badges). Recording, Paused, Saving, Ready to record. Guiding, Guiding by drift, Off target, Guiding paused, Lost. Warming up, Cancelled, Stopped (a warm-up; the action is *Warm up*). Running, Good, Kept, Pinned, Available, Installing, Went back, Failed (a version). All are shown by the one `Badge` component.

## Known open items

The 2026-12-12 consistency critique scored the solar UI 29/40 and lists its open findings with file and line ([ui-consistency-critique-2026-12-12.md](../ui-consistency-critique-2026-12-12.md)); the places where the UI does not follow its own principle are the last section of ui-guidelines.md, for the owner to decide item by item. Where the two products draw or name the same thing differently, see the second list of [design-gap-2026-12-22.md](../design-gap-2026-12-22.md).

*Owner's decisions of 2026-12-30:* the machine is the *computer* on screen; one `Badge`; one cold-camera ask; notices keep the tone of their level; the flat in use is a readout on the Camera line.
