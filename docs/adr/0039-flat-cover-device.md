# 0039. A flat cover device, first driver the Gemini flip-flat

- Status: Accepted (built; tried on one Gemini flat panel Pro)
- Date: 2026-12-10

## Context

A tester owns a Gemini flip-flat: a motorised cap over the telescope with a flat light behind it, on a CH340 USB serial adapter, like the
Gemini focuser. Opening and closing it from RustFlare lets the same app take flats without a trip to the telescope. RustFlare had no device of
that kind.

## Decision

- **A `FlatCover` / `FlatCoverDriver` trait in `rustflare-core`:** the cap's state (`closed`, `open`, `moving`, `stuck`, `unknown`),
  `set_cap(open)` that returns at once, and an optional light (`has_light`, `set_light`, `set_brightness` up to `brightness_max`).
- **A `rustflare-cover` crate** with a simulator and the Gemini driver. The driver follows INDI's `gemini_flatpanel` commands (`>H#`, `>V#`,
  `>S#`, `>O#`, `>C#`, `>L#`, `>D#`, `>B<n>#`, `>J#`) for the Pro and the revision 2; the first revision and the Lite (no cap) are not supported.
  It is offered on every CH340 port, listed by the Gemini focuser's `ch340_ports()`, since only the handshake tells the two apart.
- **The engine owns the cover like the filter wheel:** remembered for reconnection (`startup.flat_cover`), polled twice a second while the
  cap moves and every 5 s otherwise, dropped with a notice when it stops answering; a cap that reports a timeout raises a notice. The cap and the
  light never change while a recording runs.
- **Routes:** `GET /api/flat-covers` (read), `POST /api/flat-cover/connect` and `/disconnect` (session), `/cap` (moves), `/light` (session).

## Alternatives considered

- Putting the cover in the focuser crate, beside the Gemini focuser: they share an adapter, not a protocol or a purpose.
- Driving it over INDI or ASCOM Alpaca: RustFlare talks to devices directly everywhere else.

## Consequences

- No native dependency: the crate is in every build.
- Automatic flats (open, light on, take flats, light off) can now be built on top; nothing does it yet.
- Tried on one Pro (firmware 107): connection, open and close (about 20 s each), light on and off. The end stops are the device's own
  settings; on that unit the cap pressed at the end of its opening. The `>S#` answer is only partly decoded.
