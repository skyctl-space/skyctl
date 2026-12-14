//! A partial solar eclipse: the Moon's disc covers a bite of the Sun's. The Sun's centre and radius must come from the Sun's own limb (the
//! outer arc of what is lit), not from the lit crescent as a blob (its centroid sits far from the disc's centre, and a guider that centres it
//! walks the Sun out of the picture) and not from the Moon's edge (the inner arc of the crescent, a circle of another size that bounds the
//! lit part from the other side).

use skyctl_core::{Frame, PixelFormat};
use skyctl_tracking::tracker::{fit_occluder, locate_sun};

const W: usize = 1280;
const H: usize = 960;

/// The Sun (centre, radius) with the Moon's disc (centre, radius) in front of it, on a 16-bit frame with a black level and noise,
/// limb darkening on the Sun, and a faint glow where the Moon covers it is not drawn (the Moon is as dark as the sky).
fn frame(sun: (f64, f64, f64), moon: Option<(f64, f64, f64)>, seed: u32) -> Frame {
    let mut d = Vec::with_capacity(W * H * 2);
    let mut s = seed.wrapping_mul(2654435761).wrapping_add(1);
    for y in 0..H {
        for x in 0..W {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((s >> 16) as f64 / 65536.0 - 0.5) * 300.0;
            let (dx, dy) = (x as f64 - sun.0, y as f64 - sun.1);
            let rr = (dx * dx + dy * dy).sqrt() / sun.2;
            let mut v = if rr < 1.0 { 40000.0 * (1.0 - 0.35 * rr * rr) } else { 0.0 };
            if let Some(m) = moon {
                if ((x as f64 - m.0).powi(2) + (y as f64 - m.1).powi(2)).sqrt() < m.2 { v = 0.0; }
            }
            d.extend_from_slice(&((900.0 + v + noise).clamp(0.0, 65535.0) as u16).to_le_bytes());
        }
    }
    Frame::new(W as u32, H as u32, PixelFormat::Mono16, d)
}

fn off(l: &skyctl_tracking::tracker::SunLocation, sun: (f64, f64, f64)) -> (f64, f64) {
    ((l.pos.x - sun.0).hypot(l.pos.y - sun.1), l.radius - sun.2)
}

#[test]
fn the_whole_sun_is_found_where_it_is() {
    let sun = (640.0, 480.0, 300.0);
    let l = locate_sun(&frame(sun, None, 1), Some(300.0)).expect("a whole disc");
    let (d, dr) = off(&l, sun);
    assert!(d < 4.0 && dr.abs() < 6.0, "{l:?}");
}

#[test]
fn a_bite_out_of_the_sun_does_not_move_its_centre() {
    let sun = (640.0, 480.0, 300.0);
    // the Moon, a little smaller on the sky, covering the right side by a quarter, half and three quarters of the Sun's width
    for (label, mx) in [("a quarter", 640.0 + 300.0 + 280.0 - 150.0), ("a third", 640.0 + 300.0 + 280.0 - 200.0), ("a half", 640.0 + 300.0 + 280.0 - 300.0), ("two thirds", 640.0 + 300.0 + 280.0 - 400.0), ("three quarters", 640.0 + 300.0 + 280.0 - 450.0)] {
        let moon = (mx, 480.0, 280.0);
        let l = locate_sun(&frame(sun, Some(moon), 2), Some(300.0));
        let Some(l) = l else { panic!("{label}: nothing found") };
        let (d, dr) = off(&l, sun);
        assert!(d < 25.0 && dr.abs() < 25.0, "{label} covered: found centre {:?} radius {:.0}, the Sun is at ({}, {}) radius {} (off by {d:.0} px)", l.pos, l.radius, sun.0, sun.1, sun.2);
    }
}

#[test]
fn it_does_not_matter_from_where_the_moon_comes_or_how_big_it_is() {
    let sun = (600.0, 500.0, 300.0);
    // from the left, above, below-left and the upper right; a Moon a little bigger than the Sun covers more of it than a smaller one does
    for (dx, dy) in [(-1.0, 0.0), (0.0, -1.0), (-0.7, 0.7), (0.7, -0.7)] {
        for (mr, gap) in [(280.0, 200.0), (320.0, 250.0)] {
            // the Moon's centre `mr + 300 - overlap` away, so that it covers about a third of the Sun's width at the left, or more for the bigger one
            let dist = mr + 300.0 - (600.0 - gap);
            let moon = (sun.0 + dx * dist, sun.1 + dy * dist, mr);
            let l = locate_sun(&frame(sun, Some(moon), 3), Some(300.0)).unwrap_or_else(|| panic!("direction ({dx}, {dy}), Moon radius {mr}: nothing found"));
            let (d, dr) = off(&l, sun);
            assert!(d < 25.0 && dr.abs() < 25.0, "direction ({dx}, {dy}), Moon radius {mr}: centre {:?} radius {:.0}, the Sun is at ({}, {}) (off by {d:.0} px)", l.pos, l.radius, sun.0, sun.1);
        }
    }
}

#[test]
fn a_dim_shadow_across_the_disc_is_not_mistaken_for_a_bite() {
    // a shadow (a branch, a pole) across the disc is not a coverer with a limb of its own, and the lit area is still about the whole disc
    let sun = (640.0, 480.0, 300.0);
    let mut f = frame(sun, None, 4);
    let data = f.data.clone();
    let mut d = data;
    for y in 0..H { for x in 400..415 { let i = 2 * (y * W + x); let v = (u16::from_le_bytes([d[i], d[i + 1]]) as f64 * 0.5) as u16; d[i..i + 2].copy_from_slice(&v.to_le_bytes()); } }
    f = Frame::new(W as u32, H as u32, PixelFormat::Mono16, d);
    let l = locate_sun(&f, Some(300.0)).expect("the disc");
    let (dist, dr) = off(&l, sun);
    assert!(dist < 10.0 && dr.abs() < 15.0, "{l:?}");
}

#[test]
fn the_moons_edge_is_found_as_a_circle_across_the_disc() {
    let sun = (640.0, 480.0, 300.0);
    for (label, covered, mr) in [("a third", 200.0, 280.0), ("a half", 300.0, 280.0), ("two thirds, a bigger Moon", 400.0, 320.0), ("a fifth", 120.0, 300.0)] {
        // the Moon from the right, covering `covered` px of the Sun's 600 px width
        let moon = (640.0 + 300.0 + mr - covered, 480.0, mr);
        let f = frame(sun, Some(moon), 5);
        let l = locate_sun(&f, Some(300.0)).expect(label);
        let (c, r, rms) = fit_occluder(&f, l.pos, l.radius, Some(mr)).unwrap_or_else(|| panic!("{label}: no Moon edge found"));
        let off = (c.x - moon.0).hypot(c.y - moon.1);
        assert!(off < 12.0 && (r - mr).abs() < 12.0 && rms < 4.0, "{label}: found centre ({:.0}, {:.0}) radius {r:.0} rms {rms:.1}, the Moon is at ({}, {}) radius {mr} (off by {off:.0})", c.x, c.y, moon.0, moon.1);
    }
}

#[test]
fn there_is_no_moon_edge_without_a_bite_and_none_from_a_shadow_or_a_whole_disc() {
    let sun = (640.0, 480.0, 300.0);
    // the whole Sun
    assert!(fit_occluder(&frame(sun, None, 6), skyctl_core::Vec2::new(640.0, 480.0), 300.0, Some(290.0)).is_none());
    // the Moon beside the Sun, not touching it
    assert!(fit_occluder(&frame(sun, Some((640.0 + 700.0, 480.0, 280.0)), 7), skyctl_core::Vec2::new(640.0, 480.0), 300.0, Some(290.0)).is_none());
}
