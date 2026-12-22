use super::super::{hold_dark, picture_is_dark, picture_is_dark_at};
#[test]
fn a_picture_that_falls_to_a_quarter_of_its_usual_light_is_dark_but_not_while_the_exposure_just_changed() {
    assert!(picture_is_dark(true, 0.064, 0.003, false), "the 2026-11-26 shadow: 0.064 to 0.003");
    assert!(picture_is_dark(true, 0.4, 0.09, false));
    assert!(!picture_is_dark(true, 0.4, 0.2, false), "thin cloud halving the light is not darkness");
    assert!(!picture_is_dark(false, 0.4, 0.01, false), "just after an exposure change the level is meaningless");
    assert!(hold_dark(true, 40_000.0, 1_000.0), "the corona exposure (40 times) is not the Sun coming back");
    assert!(!hold_dark(true, 1_500.0, 1_000.0) && !hold_dark(false, 40_000.0, 1_000.0) && !hold_dark(true, 40_000.0, 0.0));
    assert!(picture_is_dark(false, 0.4, 0.4, true), "a dark picture stays dark through the seconds after an exposure change (corona exposure undone in totality)");
    assert!(!picture_is_dark(true, 0.005, 0.0001, false), "no reference yet, or a night sky: nothing to compare with");
    // the hysteresis: the crescent that returns after totality must be brighter than the one that went before it is trusted again
    assert!(!picture_is_dark(true, 0.4, 0.11, false));
    assert!(picture_is_dark(true, 0.4, 0.11, true), "27 percent of the light is not enough to resume after being dark");
    assert!(!picture_is_dark(true, 0.4, 0.13, true));
}

#[test]
fn a_dim_part_of_the_moon_is_not_darkness_but_a_real_shadow_still_is() {
    let moon = crate::status::Profile::Moon.dark_shares();
    // a mare after the bright highlands: 20 percent of the usual light, the Moon is still in the field (#217)
    assert!(!picture_is_dark_at(true, 0.30, 0.06, false, moon));
    assert!(picture_is_dark(true, 0.30, 0.06, false), "the Sun's rule is unchanged");
    // cloud or a shadow over the Moon takes it much further
    assert!(picture_is_dark_at(true, 0.30, 0.01, false, moon));
    assert!(picture_is_dark_at(true, 0.064, 0.003, false, moon));
    // and it needs more than 10 percent to come back
    assert!(picture_is_dark_at(true, 0.30, 0.04, true, moon));
    assert!(!picture_is_dark_at(true, 0.30, 0.06, true, moon));
    assert_eq!(crate::status::Profile::SunHa.dark_shares(), (0.25, 0.30));
}

#[test]
fn a_dark_picture_or_a_rough_fit_does_not_teach_the_disc_radius() {
    use crate::engine::Engine;
    use skyctl_core::Vec2;
    use skyctl_tracking::tracker::SunLocation;
    let fit = |r: f64, rms: f64| SunLocation { pos: Vec2::new(500.0, 400.0), radius: r, partial: true, radius_from_optics: Some(false), fit_rms: Some(rms) };
    // the 2026-12-22 phantoms: no Sun in the picture, a free fit of amplified noise (r 337 to 420, RMS 3.4)
    assert!(!Engine::may_learn_radius(true, Some(&fit(355.0, 3.4))), "nothing is learned in the dark");
    assert!(!Engine::may_learn_radius(true, Some(&fit(300.0, 1.0))), "not even a good arc while the picture is dark");
    assert!(!Engine::may_learn_radius(false, Some(&fit(355.0, 3.4))), "a rough fit is not a limb arc");
    assert!(Engine::may_learn_radius(false, Some(&fit(299.0, 1.0))), "a real arc still teaches");
    assert!(Engine::may_learn_radius(false, None));
}
