//! The filters of the ZFilter algorithm, derived from their definitions. This file is SkyCtl's own and holds no PHD2 code and no table
//! of coefficients: PHD2 (and the mkfilter program it is based on) reads the Bessel poles from a printed table of twelve digits; here
//! they are computed, so they are exact to the last bit of an `f64`, and the filters differ from PHD2's by what its table rounds away
//! (about 1e-12 relative). The golden vectors of PHD2 are only compared with (`tests/phd2_golden.rs`, tolerance 1e-11 on the
//! coefficients and 1e-12 on the outputs).
//!
//! # The derivation
//!
//! A low-pass filter of order `n` and corner period `P` samples (PHD2 takes `P = 4 x expFactor`, that is, a corner at the frequency
//! `alpha = 1/P` cycles per sample) is made in four steps.
//!
//! 1. **The analog prototype**, with its 3 dB point at 1 rad/s, given by its poles in the left half of the s plane.
//!    * *Butterworth* (flattest magnitude): the poles are the `n` roots of `s^(2n) = (-1)^(n+1)` that lie in the left half plane,
//!      `s_k = exp(j pi (2k + n + 1) / (2n))` for `k = 0 .. n-1`. Its 3 dB point is at 1 rad/s by construction.
//!    * *Bessel* (flattest group delay): the poles are the roots of the reverse Bessel polynomial
//!      `theta_n(s) = sum_{k=0..n} a_k s^k`, `a_k = (2n - k)! / (2^(n-k) k! (n-k)!)`, found with the Durand-Kerner iteration
//!      (all roots at once, complex arithmetic, to 1e-15). `theta_n` gives a delay of 1 s, not a 3 dB point of 1 rad/s, so the poles are
//!      divided by `w3`, the frequency where `|theta_n(0) / theta_n(j w3)| = 1/sqrt(2)`, found by bisection (the magnitude falls
//!      monotonically).
//! 2. **Frequency scaling with pre-warp.** The bilinear transform squeezes the whole frequency axis into `0 .. 0.5` cycles per sample
//!    and maps a frequency `w` to `2 tan(w/2)`; to put the 3 dB point at `2 pi alpha` after the transform, the prototype is scaled by
//!    `Wc = 2 tan(pi alpha)`: `s_k <- s_k Wc`.
//! 3. **The bilinear transform** `z = (2 + s) / (2 - s)` takes every pole to the z plane, inside the unit circle. The filter has `n`
//!    zeros, all at `z = -1`.
//! 4. **The difference equation.** Multiplying out `prod (z - z_k)` for the poles (the denominator `B(z)`, monic, degree `n`) and
//!    `(z + 1)^n` for the zeros (the numerator `A(z)`) gives real coefficients (the poles come in conjugate pairs). The filter is
//!    `y[t] = sum_i x_i u[t-i] + sum_{i>=1} y_i y[t-i]` with `x_i = a_(n-i)` (the coefficient of `z^(n-i)` in `A`), `y_i = -b_(n-i)`
//!    and the input scaled by the gain at DC, `|A(1)/B(1)|`, so that a constant input comes out unchanged.

/// The two designs ZFilter uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Design {
    Bessel,
    Butterworth,
}

impl Design {
    pub fn name(self) -> &'static str {
        match self {
            Design::Bessel => "Bessel",
            Design::Butterworth => "Butterworth",
        }
    }
}

/// A designed filter: `x` are the coefficients of the input history, `y` those of the output history (`y[0]` is -1 and not used), `gain` the
/// gain at DC that the input is divided by.
#[derive(Clone, Debug)]
pub struct Filter {
    pub design: Design,
    pub order: usize,
    pub gain: f64,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    fn new(re: f64, im: f64) -> C {
        C { re, im }
    }
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: C) -> C {
        C::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn div(self, o: C) -> C {
        let d = o.re * o.re + o.im * o.im;
        C::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    fn scale(self, k: f64) -> C {
        C::new(self.re * k, self.im * k)
    }
    fn conj(self) -> C {
        C::new(self.re, -self.im)
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
}

/// `n!` as a float.
fn factorial(n: usize) -> f64 {
    (1..=n).fold(1.0, |a, k| a * k as f64)
}

/// The coefficients `a_0 .. a_n` of the reverse Bessel polynomial.
fn bessel_polynomial(n: usize) -> Vec<f64> {
    (0..=n).map(|k| factorial(2 * n - k) / (2f64.powi((n - k) as i32) * factorial(k) * factorial(n - k))).collect()
}

/// `sum a_k x^k` for a complex `x`, by Horner's rule.
fn horner(a: &[f64], x: C) -> C {
    a.iter().rev().fold(C::new(0.0, 0.0), |acc, &c| acc.mul(x).add(C::new(c, 0.0)))
}

/// All the roots of the polynomial with real coefficients `a` (the last one non-zero), by Durand-Kerner.
fn roots(a: &[f64]) -> Vec<C> {
    let n = a.len() - 1;
    let lead = a[n];
    let monic: Vec<f64> = a.iter().map(|c| c / lead).collect();
    // start on a circle that holds the roots, off the axes so that no two starts are conjugates
    let radius = 1.0 + monic[..n].iter().fold(0.0f64, |m, c| m.max(c.abs()));
    let mut z: Vec<C> = (0..n).map(|k| C::new(radius, 0.0).mul(C::new(0.4, 0.9).scale(1.0 / 0.9850).mul(unit(k, n)))).collect();
    for _ in 0..500 {
        let mut worst = 0.0f64;
        for i in 0..n {
            let mut den = C::new(1.0, 0.0);
            for j in 0..n {
                if j != i {
                    den = den.mul(z[i].sub(z[j]));
                }
            }
            let step = horner(&monic, z[i]).div(den);
            z[i] = z[i].sub(step);
            worst = worst.max(step.abs());
        }
        if worst < 1e-16 {
            break;
        }
    }
    z
}

/// The `k`-th of `n` points on the unit circle.
fn unit(k: usize, n: usize) -> C {
    let t = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
    C::new(t.cos(), t.sin())
}

/// The poles of the prototype with its 3 dB point at 1 rad/s, in the left half plane: a real one first (odd order) and then each
/// complex one followed by its conjugate.
fn prototype_poles(design: Design, n: usize) -> Vec<C> {
    match design {
        Design::Butterworth => (0..n)
            .map(|k| {
                let t = std::f64::consts::PI * (2 * k + n + 1) as f64 / (2 * n) as f64;
                C::new(t.cos(), t.sin())
            })
            .collect(),
        Design::Bessel => {
            let a = bessel_polynomial(n);
            // the frequency of the 3 dB point: |theta(0)|^2 * 2 = |theta(jw)|^2, the magnitude grows with w
            let target = 2.0 * a[0] * a[0];
            let f = |w: f64| {
                let v = horner(&a, C::new(0.0, w));
                v.re * v.re + v.im * v.im - target
            };
            let (mut lo, mut hi) = (0.0, 1.0);
            while f(hi) < 0.0 {
                hi *= 2.0;
            }
            for _ in 0..200 {
                let mid = 0.5 * (lo + hi);
                if f(mid) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let w3 = 0.5 * (lo + hi);
            let mut all = roots(&a);
            for p in all.iter_mut() {
                *p = p.scale(1.0 / w3);
            }
            // a real pole (its imaginary part is rounding noise) first, then each pair with the positive imaginary part first
            let mut real: Vec<C> = all.iter().copied().filter(|p| p.im.abs() < 1e-9).map(|p| C::new(p.re, 0.0)).collect();
            let mut upper: Vec<C> = all.iter().copied().filter(|p| p.im >= 1e-9).collect();
            upper.sort_by(|p, q| p.im.partial_cmp(&q.im).unwrap());
            for p in upper {
                real.push(p);
                real.push(p.conj());
            }
            real
        }
    }
}

/// `prod (z - w_k)` as its coefficients, the constant term first and the (monic) leading one last.
fn expand(w: &[C]) -> Vec<C> {
    let mut c = vec![C::new(0.0, 0.0); w.len() + 1];
    c[0] = C::new(1.0, 0.0);
    for (done, wk) in w.iter().enumerate() {
        // multiply the polynomial of degree `done` by (z - wk)
        let nw = C::new(-wk.re, -wk.im);
        for i in (1..=done + 1).rev() {
            c[i] = nw.mul(c[i]).add(c[i - 1]);
        }
        c[0] = nw.mul(c[0]);
    }
    c
}

fn evaluate(c: &[C], z: C) -> C {
    c.iter().rev().fold(C::new(0.0, 0.0), |acc, &k| acc.mul(z).add(k))
}

/// The filter of `order` and corner at `alpha` cycles per sample (`alpha = 1 / corner period`, under 0.5).
pub fn design(kind: Design, order: usize, alpha: f64) -> Filter {
    let wc = 2.0 * (std::f64::consts::PI * alpha).tan();
    let zpoles: Vec<C> = prototype_poles(kind, order)
        .into_iter()
        .map(|p| {
            let s = p.scale(wc);
            C::new(2.0, 0.0).add(s).div(C::new(2.0, 0.0).sub(s))
        })
        .collect();
    let zzeros = vec![C::new(-1.0, 0.0); order];
    let top = expand(&zzeros);
    let bot = expand(&zpoles);
    let one = C::new(1.0, 0.0);
    let dc = evaluate(&top, one).div(evaluate(&bot, one));
    let lead = bot[order].re;
    let x = (0..=order).map(|i| top[order - i].re / lead).collect();
    let y = (0..=order).map(|i| -(bot[order - i].re / lead)).collect();
    Filter { design: kind, order, gain: dc.abs(), x, y }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn magnitude(f: &Filter, w: f64) -> f64 {
        // |H(e^{jw})| of the filter as ZFilter runs it (the input is divided by the gain)
        let z = C::new(w.cos(), w.sin());
        let zinv = C::new(1.0, 0.0).div(z);
        let (mut num, mut den) = (C::new(0.0, 0.0), C::new(1.0, 0.0));
        let mut p = C::new(1.0, 0.0);
        for i in 0..f.x.len() {
            num = num.add(p.scale(f.x[i]));
            if i >= 1 {
                den = den.sub(p.scale(f.y[i]));
            }
            p = p.mul(zinv);
        }
        num.div(den).abs() / f.gain
    }

    #[test]
    fn the_bessel_poles_of_order_four_are_the_known_ones() {
        // the roots of s^4 + 10 s^3 + 45 s^2 + 105 s + 105 are -2.8962 +- 0.8672j and -2.1038 +- 2.6574j; the 3 dB point of the order 4 filter is at 2.1139 rad/s
        let p = prototype_poles(Design::Bessel, 4);
        assert_eq!(p.len(), 4);
        let w3 = 2.113917;
        let want = [(-2.896211 / w3, 0.867234 / w3), (-2.896211 / w3, -0.867234 / w3), (-2.103789 / w3, 2.657418 / w3), (-2.103789 / w3, -2.657418 / w3)];
        for (got, (re, im)) in p.iter().zip(want) {
            assert!((got.re - re).abs() < 3e-5 && (got.im - im).abs() < 3e-5, "{got:?} {re} {im}");
        }
    }

    #[test]
    fn the_prototype_is_three_db_down_at_one_radian_per_second() {
        for n in 1..=8 {
            for d in [Design::Bessel, Design::Butterworth] {
                let poles = prototype_poles(d, n);
                assert_eq!(poles.len(), n);
                assert!(poles.iter().all(|p| p.re < 0.0), "{d:?} {n}");
                // |H(j)|^2 = prod |p|^2 / |j - p|^2 for an all-pole filter
                let mut m = 1.0;
                for p in &poles {
                    m *= p.abs() / C::new(0.0, 1.0).sub(*p).abs();
                }
                assert!((m - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12, "{d:?} {n}: {m}");
            }
        }
    }

    #[test]
    fn the_digital_filter_is_unity_at_dc_and_three_db_down_at_the_corner() {
        for d in [Design::Bessel, Design::Butterworth] {
            for corner in [4.0, 6.0, 8.0, 20.0, 40.0] {
                let f = design(d, 4, 1.0 / corner);
                assert_eq!((f.x.len(), f.y.len()), (5, 5));
                assert_eq!(f.y[0], -1.0);
                assert!((magnitude(&f, 0.0) - 1.0).abs() < 1e-12);
                let at_corner = magnitude(&f, 2.0 * std::f64::consts::PI / corner);
                assert!((at_corner - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9, "{d:?} {corner}: {at_corner}");
                // the numerator is (z+1)^4
                assert_eq!(f.x.iter().map(|v| v.round()).collect::<Vec<_>>(), [1.0, 4.0, 6.0, 4.0, 1.0]);
            }
        }
    }

    #[test]
    fn the_design_of_the_simplest_case_can_be_checked_by_hand() {
        // order 1, corner at 1/4 cycle per sample: Wc = 2 tan(pi/4) = 2, the pole is s = -2, z = (2 - 2)/(2 + 2) = 0: a filter y = (u[t] + u[t-1]) / 2 (its gain at DC is 2)
        let f = design(Design::Butterworth, 1, 0.25);
        assert!((f.gain - 2.0).abs() < 1e-12, "{}", f.gain);
        assert!((f.x[0] - 1.0).abs() < 1e-12 && (f.x[1] - 1.0).abs() < 1e-12 && f.y[1].abs() < 1e-12);
    }
}
