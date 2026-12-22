# 28. Controls on the picture: mode, record, slew pad and Go to card

Date: 2026-12-04. Status: Accepted (the trial is over, owner's decision 2026-12-22; simulator and browser tests pass). The shape and the reasons are in [the proposal](../project/proposal-picture-controls.md).

## Context

[ADR 0022](0022-fixed-view-and-overlay-chips.md) put messages on the picture, not actions. First tries of long exposure and plate solving showed that the things done again and again at the telescope were in panels: the slew pad was only on the Aim tab (crowded already), Video or Long exposure was a section of the Camera tab, the Start button's long label changed meaning with the mode, and a Go to showed no progress. A card with a tiny close mark could not be closed on a phone.

## Decision

1. **On the picture:** what is done again and again, and what must be reachable at once: the mode switch and the record control (in the Start strip, on every tab), the **Slew** pad, the **Go to** card and **Plate solve**. Setting things up stays in the tabs.
2. **Every card closes the same way** (`PictureCard`): a labelled **Close ✕** in a header that stays put, Escape, and a chip that opens it again. Closing a card never stops what runs behind it.
3. **One card at a time** (`pictureCard.ts`): opening one closes the other, so the picture is never covered twice. A Go to opens its card by itself.
4. **The record control is one round control** that keeps its place and size: a red circle when idle; a stop square inside a ring that fills with the share of the whole sequence done while it runs; **Snap** is only there in Video mode. In Still mode the camera does not expose continuously: the record button becomes **Expose** and takes one picture per press, shown and not saved (`PUT /api/camera/manual-exposure`, `POST /api/camera/expose`); **Save** (where Snap is) keeps the last one as FITS (`POST /api/capture/last-exposure`). The mode switch (**Video | Still**) sits beside it.
5. **The slew pad replaces the one on the Aim tab** (which had become crowded). It is a hold-to-move pad with the mount's own speeds and a STOP that is always on it; the arrow keys work with it closed; it is greyed with its reason while the mount is parked or a Go to runs (the Go to card has STOP).
6. **The Go to card** shows From, Now, To and the distance left, a wide STOP, step 1 or 2 of 2 when the mount is sent again, and how far off it stopped. The server reports the target position, the start position, the distance left and the attempt in `status.goto`.

## Alternatives considered

- **The mode switch in the picture's corner:** the owner chose it beside the record control, where the thumb already is.
- **Keeping the pad on the Aim tab too:** two places for the riskiest control; the owner chose to replace it.
- **A modal that blocks the picture during a Go to:** you could not watch the target; a card with a chip does not block.

## Consequences

- New things on the picture must use `PictureCard` and the one-card rule, and are greyed with a reason like everything else.
- The record control's states (ring, stop square) are tested in the browser tests on phone and desktop sizes; the guided tour points at the mode switch and the Slew button.
- The slew pad must be tried by the owner on a real mount (hardware checklist, Slew pad row) before it is called done.
