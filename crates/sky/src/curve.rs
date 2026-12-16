//! The altitude curve of a night, sampled.

use crate::horizon::Site;
use crate::target::Target;

/// `n` points (at least 2) from `t_start` to `t_end` inclusive, evenly spaced: (Unix seconds, altitude in degrees, geometric). A fixed object's
/// apparent place is computed once for the middle of the span.
pub fn altitude_curve(
    target: Target,
    site: Site,
    t_start: f64,
    t_end: f64,
    n: usize,
) -> Vec<(f64, f64)> {
    let n = n.max(2);
    let s = target.sampler(site, 0.5 * (t_start + t_end));
    (0..n)
        .map(|i| {
            let t = t_start + (t_end - t_start) * i as f64 / (n - 1) as f64;
            (t, s.altitude(t))
        })
        .collect()
}
