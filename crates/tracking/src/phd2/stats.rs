// Ported from PHD2 (https://github.com/OpenPHDGuiding/phd2, commit 9174a18034f2423a5365bffea421b282a08f280c, BSD-3-Clause):
// src/guiding_stats.cpp and .h (`WindowedAxisStats`: `AddGuideInfo`, `RemoveOldestEntry`, `GetCount`, `GetMedian`, `GetLinearFitResults`, `ClearAll`). Copyright (c) 2006-2010 Craig Stark,
// (c) 2012 Bret McKee, (c) 2013-2019 Open PHD Guiding development team. The licence conditions and the disclaimer are in
// LICENSE.phd2 at the repository root; see the header of `algo/mod.rs`. SkyCtl is not affiliated with or endorsed by the PHD2 project.

//! PHD2's windowed statistics, as much as LowPass and LowPass2 use: a list of (time, position) entries with running sums that are added
//! when an entry comes in and subtracted when the oldest leaves, in PHD2's order. The fit is computed from the sums, not from the entries:
//! a recomputed fit differs from PHD2's in the last bits (the sums keep the rounding of every addition and subtraction), and the golden
//! vectors are bit exact.
//!
//! Left out because nothing here reads it: the minimum, maximum and largest step of the window, the reversal and move counts, the
//! variance and the fit's sigma and R-squared.

use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct WindowedAxisStats {
    entries: VecDeque<(f64, f64)>,
    sum_x: f64,
    sum_y: f64,
    sum_xy: f64,
    sum_x_sq: f64,
    /// `autoWindowing` and `windowSize`: with a size above zero, an entry that makes the list longer than that removes the oldest.
    window: usize,
}

impl WindowedAxisStats {
    /// `WindowedAxisStats(AutoWindowSize)`: zero means the client trims the list itself (LowPass).
    pub fn new(auto_window: usize) -> WindowedAxisStats {
        WindowedAxisStats {
            entries: VecDeque::new(),
            sum_x: 0.0,
            sum_y: 0.0,
            sum_xy: 0.0,
            sum_x_sq: 0.0,
            window: auto_window,
        }
    }

    /// `ClearAll`.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.sum_x = 0.0;
        self.sum_y = 0.0;
        self.sum_xy = 0.0;
        self.sum_x_sq = 0.0;
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// `AddGuideInfo` (the guide amount is not used by LowPass and LowPass2, it is always 0 there).
    pub fn add(&mut self, delta_t: f64, star_pos: f64) {
        self.sum_x += delta_t;
        self.sum_xy += delta_t * star_pos;
        self.sum_x_sq += delta_t * delta_t;
        self.sum_y += star_pos;
        self.entries.push_back((delta_t, star_pos));
        if self.window > 0 && self.entries.len() > self.window {
            self.remove_oldest();
        }
    }

    /// `RemoveOldestEntry`.
    pub fn remove_oldest(&mut self) {
        if let Some((delta_t, val)) = self.entries.pop_front() {
            self.sum_y -= val;
            self.sum_x -= delta_t;
            self.sum_x_sq -= delta_t * delta_t;
            self.sum_xy -= delta_t * val;
        }
    }

    /// `GetMedian`: the middle of the sorted positions, the mean of the two in the middle for an even count; none gives 0.
    pub fn median(&self) -> f64 {
        let sz = self.entries.len();
        if sz > 1 {
            let mut sorted: Vec<f64> = self.entries.iter().map(|e| e.1).collect();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let ctr = sz / 2;
            if sz % 2 == 1 {
                sorted[ctr]
            } else {
                (sorted[ctr] + sorted[ctr - 1]) / 2.0
            }
        } else if sz == 1 {
            self.entries[0].1
        } else {
            0.0
        }
    }

    /// `GetLinearFitResults`, the slope and the intercept (PHD2's expressions, in its order); one entry or none gives 0 and 0.
    pub fn linear_fit(&self) -> (f64, f64) {
        let n = self.entries.len();
        if n <= 1 {
            return (0.0, 0.0);
        }
        let num_vals = n as f64;
        let slope = ((num_vals * self.sum_xy) - (self.sum_x * self.sum_y))
            / ((num_vals * self.sum_x_sq) - (self.sum_x * self.sum_x));
        let intcpt = (self.sum_y - (slope * self.sum_x)) / num_vals;
        (slope, intcpt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_of_odd_and_even_counts() {
        let mut s = WindowedAxisStats::new(0);
        assert_eq!(s.median(), 0.0);
        s.add(0.0, 5.0);
        assert_eq!(s.median(), 5.0);
        s.add(1.0, 1.0);
        assert_eq!(s.median(), 3.0);
        s.add(2.0, 9.0);
        assert_eq!(s.median(), 5.0);
    }

    #[test]
    fn the_fit_of_a_line_and_the_window() {
        let mut s = WindowedAxisStats::new(4);
        for i in 0..10 {
            s.add(i as f64, 2.0 * i as f64 + 1.0);
        }
        assert_eq!(s.count(), 4);
        let (slope, intcpt) = s.linear_fit();
        assert!(
            (slope - 2.0).abs() < 1e-9 && (intcpt - 1.0).abs() < 1e-9,
            "{slope} {intcpt}"
        );
        s.clear();
        assert_eq!((s.count(), s.linear_fit()), (0, (0.0, 0.0)));
    }
}
