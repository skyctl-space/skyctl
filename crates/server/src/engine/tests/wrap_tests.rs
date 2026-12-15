use super::super::wrap_unsafe;

#[test]
fn a_burst_is_only_given_up_on_when_the_camera_would_get_to_it_before_the_stack_is_done() {
    // the next burst fits in what is left: never a problem, however slow the stack
    assert!(!wrap_unsafe(200.0, 100.0, 60.0, 2.0, 57.0));
    // it does not fit, and the stack (5 s, margin 2 = 10 s) needs longer than the 50 frames at 57 fps (0.9 s) that are left
    assert!(wrap_unsafe(50.0, 100.0, 5.0, 2.0, 57.0));
    // the same stack has time when 600 frames (10.5 s) are left
    assert!(!wrap_unsafe(600.0, 700.0, 5.0, 2.0, 57.0));
    // the margin decides the borderline: 5 s x 2 = 10 s against 10.5 s is fine, against a margin of 3 it is not
    assert!(wrap_unsafe(600.0, 700.0, 5.0, 3.0, 57.0));
    // nothing left at all
    assert!(wrap_unsafe(0.0, 10.0, 0.1, 1.0, 57.0));
}
