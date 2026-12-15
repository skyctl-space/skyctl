use super::super::*;

#[test]
fn the_time_left_of_a_stack_from_memory() {
    assert_eq!(stack_left(std::iter::empty()), None);
    let now = Instant::now();
    // 1000 frames at 0.06 s: 60 s, just sent
    let left = stack_left([(now, 60.0)].into_iter()).unwrap();
    assert!((59.0..=60.0).contains(&left), "{left}");
    // two bursts add up, counted from the oldest
    let left = stack_left([(now, 60.0), (now, 30.0)].into_iter()).unwrap();
    assert!((89.0..=90.0).contains(&left), "{left}");
    // longer than expected: zero, never negative
    let old = Instant::now() - Duration::from_secs(100);
    assert_eq!(stack_left([(old, 60.0)].into_iter()), Some(0.0));
}
