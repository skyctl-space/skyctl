//! The Moon by day through a long lens, real frames (ASI533MC Pro on a C11 at its native 2800 mm: 0.277 arcsec per pixel, the Moon
//! 3512 px in radius, far bigger than the 3008 px frame), taken 2026-11-29 while the mount was slewed over the Moon in steps.
//!
//! What a frame can hold: a limb with sky beyond it (every side of the frame is in the set), the terminator (a soft edge, which must not
//! be fitted), the interior alone (craters, maria: no edge at all), and a frame with no Moon in it. `locate_moon` must return the limb's
//! circle for the first kind and nothing for the others: a wrong circle is worse than none (the guider and the outline follow it).
//!
//! The frames are stored small: the red channel of the Bayer mosaic every 8 pixels (the channel and the grid the detector reads),
//! as 8-bit PGM files, enlarged back here to the full 3008 x 3008 by repeating each pixel. That keeps the limbs, the terminator and the
//! flat sky, which is what the detector looks at, in 140 kB a frame. The expected centres were measured on the full-size frames and
//! checked by eye with the fitted circle drawn on each. Two short limbs in a corner of the frame are missed on purpose (nothing is
//! better than a wrong circle): `p01` and `q01` of the same session are not in the set.

use skyctl_core::{Frame, PixelFormat};
use skyctl_tracking::tracker::locate_moon;

const SIDE: usize = 3008;
const STEP: usize = 8;
const RADIUS_PX: f64 = 3512.0;

fn frame(name: &str) -> Frame {
    let path = format!("{}/tests/data/moon/{name}.pgm", env!("CARGO_MANIFEST_DIR"));
    let b = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    // "P5\n376 376\n255\n" then the pixels
    let mut nl = 0;
    let start = b.iter().position(|&c| { if c == b'\n' { nl += 1; } nl == 3 }).unwrap() + 1;
    let n = SIDE / STEP;
    let px = &b[start..];
    assert_eq!(px.len(), n * n, "{name}: size");
    let mut d = vec![0u8; SIDE * SIDE * 2];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let v = ((px[(y / STEP) * n + x / STEP] as u16) << 8) | 0x80;
            d[2 * (y * SIDE + x)..2 * (y * SIDE + x) + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    Frame::new(SIDE as u32, SIDE as u32, PixelFormat::Mono16, d)
}

/// (frame, where the limb's circle has its centre in pixels, or None when there is no limb to find)
const CASES: &[(&str, Option<(f64, f64)>)] = &[
    ("p02", Some((3710.0, 3096.0))),  // limb across the upper left, the Moon lower right
    ("p05", Some((2689.0, 4793.0))),  // limb along the top left, sky above
    ("p06", Some((1606.0, 3699.0))),  // limb along the top edge
    ("p12", Some((1132.0, 3583.0))),  // top edge again, brighter sky
    ("q02", Some((-2248.0, 2478.0))), // limb down the right side, sky to the right
    ("q03", Some((-2433.0, 244.0))),  // limb curving away at the lower left of the Moon, sky right and below
    ("q05", Some((-1312.0, 1298.0))), // limb down the right side, sky to the right
    ("t1", Some((3330.0, 2890.0))),   // limb in the upper left corner and along the left
    ("p07", None),                    // interior (a ray crater), a few pixels of sky at a corner
    ("p08", None),                    // interior with the shading of the terminator at the lower left
    ("p09", None),                    // terminator side: dark and shadowed, no sky
    ("p10", None),                    // terminator side
    ("p11", None),                    // interior only (a mare)
    ("q04", None),                    // sky only, no Moon in the frame
];

#[test]
fn a_limb_gives_its_circle_and_everything_else_gives_nothing() {
    let mut wrong = vec![];
    for (name, want) in CASES {
        let got = locate_moon(&frame(name), Some(RADIUS_PX));
        match (want, got) {
            (None, None) => {}
            (None, Some(l)) => wrong.push(format!("{name}: no limb in this frame, but found centre ({:.0}, {:.0}) radius {:.0}", l.pos.x, l.pos.y, l.radius)),
            (Some(w), None) => wrong.push(format!("{name}: expected the limb with centre {w:?}, found nothing")),
            (Some(w), Some(l)) => {
                let off = (l.pos.x - w.0).hypot(l.pos.y - w.1);
                if off > 60.0 || (l.radius / RADIUS_PX - 1.0).abs() > 0.06 {
                    wrong.push(format!("{name}: centre ({:.0}, {:.0}) radius {:.0}, expected {w:?} (off by {off:.0} px)", l.pos.x, l.pos.y, l.radius));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The frames of one session are 1.5 to 4.5 slew-seconds apart at 8x sidereal (434 px a second along the mount's axes): the limb found
/// in two of them must be where the commanded move says, whatever the fit did. q02 -> q03 is both axes at 8x, primary - and secondary -
/// for 3.5 s: a pure move up the frame of about 2100 px, a few hundred px sideways at most.
#[test]
fn two_frames_a_known_slew_apart_find_the_limb_where_the_move_says() {
    let a = locate_moon(&frame("q02"), Some(RADIUS_PX)).expect("q02");
    let b = locate_moon(&frame("q03"), Some(RADIUS_PX)).expect("q03");
    let (dx, dy) = (b.pos.x - a.pos.x, b.pos.y - a.pos.y);
    let moved = dx.hypot(dy);
    assert!((1700.0..2500.0).contains(&moved), "moved {moved:.0} px ({dx:.0}, {dy:.0}), the slew predicts about 2100");
}
