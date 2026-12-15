use super::super::{pointing_every_ms, pointing_max_age};
use std::time::Duration;

#[test]
fn the_age_a_position_may_have_follows_the_interval_it_is_read_at() {
    // a mount read every 5 s (a Sky-Watcher, any non-iOptron at rest): a reading up to 10 s old is a reading, not a refusal half the time
    let every = pointing_every_ms(false, false, false, false);
    assert_eq!(every, 5_000);
    assert_eq!(pointing_max_age(every), Duration::from_secs(10));
    // never under 3 s, also for a mount read every second or every 2 s
    assert_eq!(pointing_max_age(pointing_every_ms(true, true, false, false)), Duration::from_secs(3));
    assert_eq!(pointing_max_age(2_000), Duration::from_secs(4));
    // an iOptron at rest (10 s) and a slow one (30 s)
    assert_eq!(pointing_max_age(pointing_every_ms(true, false, false, false)), Duration::from_secs(20));
    assert_eq!(pointing_max_age(pointing_every_ms(true, false, false, true)), Duration::from_secs(60));
}

#[test]
fn an_ioptron_that_answers_fast_is_asked_every_second_while_the_pad_moves_it_and_a_slow_one_is_spared() {
    assert_eq!(pointing_every_ms(true, true, false, false), 1_000, "pad held, fast mount");
    assert_eq!(pointing_every_ms(true, true, false, true), 5_000, "pad held, slow replies");
    assert_eq!(pointing_every_ms(true, false, true, false), 2_000, "slewing");
    assert_eq!(pointing_every_ms(true, false, false, false), 10_000, "at rest, fast");
    assert_eq!(pointing_every_ms(true, false, false, true), 30_000, "at rest, slow: the old rule");
    // other mounts keep their old rates, whatever the pad does
    assert_eq!(pointing_every_ms(false, true, false, false), 5_000);
    assert_eq!(pointing_every_ms(false, false, true, false), 2_000);
}
