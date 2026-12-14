# Notice: third-party code and ideas

## Vidoxide (MIT)

<https://github.com/GreatAttractor/vidoxide> — Copyright (c) 2020-2024 Filip Szczerek. Licence text: `LICENSE.vidoxide`.

| RustFlare file | Derived from (Vidoxide `src/`) | What changed |
|---|---|---|
| `crates/mount/src/zwo.rs` | `mount/zwo.rs` (also © 2024 Diego Dompe) | Generic I/O + unit tests; guide-rate clamp fix; solar/lunar/sidereal rate; `stop()` keeps tracking (ADR 0007) |
| `crates/core/src/mount.rs` | `mount/mod.rs` | `RadPerSec`, `SlewSpeed`, `Axis`, sidereal constants; trait reshaped |
| `crates/tracking/src/tracker.rs` | `tracking.rs` | Anchor tracker ported to `Frame`; full-disc and limb trackers are new |
| `crates/tracking/src/guiding.rs` | `guiding.rs` | Direction maths and guide loop kept; timing restructured as pure state machines; automatic calibration is new |
| `crates/capture/src/ser.rs` | `output/ser.rs` | Timestamp trailer, standard signature, tests |
| `crates/core/src/camera.rs` | `camera/mod.rs` | Control model simplified to a list of `ControlDesc` |

## Other references (no code copied)

- Vidoxide `camera/drivers/asi.rs` and `ext/libasicamera-sys` (MIT, see above) — consulted for the ASI SDK call sequence (open, init, video capture). `crates/camera/src/asi.rs` is written from `ASICamera2.h` and declares its own minimal FFI; the vendor library is loaded at run time and not redistributed.
- INDIGO `indigo_mount_asi.c` (<https://github.com/indigo-astronomy/indigo>) — consulted to confirm the ZWO `:TS#`/`:TQ#`/`:TL#` commands and the 0.1–0.9 guide-rate range.
- `playerone-sdk` / `playerone-sdk-sys` crates — used as dependencies. `playerone-sdk-sys` bundles Player One's proprietary `libPlayerOneCamera`; redistributed under the SDK's licence ("any products without any restrictions", copyright notice kept): see `packaging/licenses/PlayerOne-SDK-LICENSE.txt`, installed in `/usr/share/doc/rustflare/`.

## ToupTek SDK (libtoupcam)

ToupTek SDK (libtoupcam), version 60.33015.20261024, (c) ToupTek, used to drive ToupTek and compatible cameras and filter wheels. The library ships unmodified in the package (`/opt/rustflare/lib/libtoupcam.so`). ToupTek's SDK has no licence text; ToupTek support wrote on 2026-12-14 that no licence is required and asked that the SDK and its version be acknowledged, as it is here, in More, *About* in the app and in `/usr/share/doc/rustflare/NOTICE-TOUPTEK-SDK.txt` (source `vendor/toupcam/NOTICE-TOUPTEK-SDK.txt`; [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md), addendum).
