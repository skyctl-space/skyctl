//! Aligning a frame to the stack by its stars: triangle matching, then a least-squares similarity transform.
//!
//! Every triple of the brightest `TRI_STARS` stars is a triangle; its sides sorted a <= b <= c give the descriptor (a/c, b/c),
//! which does not change with shift, rotation or scale (nor with a mirror, which the transform fit then rejects). A frame
//! triangle that matches a reference triangle within `TRI_TOL` proposes a transform (vertices are paired by the opposite side's
//! rank). The best `MAX_HYPOTHESES` proposals are scored by how many frame stars land within `tol` of a reference star; the best
//! is refined by a few least-squares fits on its inliers (Umeyama, 2-D). With scale off (the default) the fit is a pure
//! rotation plus shift, and a proposal whose scale is more than `max_scale_dev` from 1 is dropped.

use super::stars::Star;

pub const TRI_STARS: usize = 40;
const TRI_TOL: f32 = 0.02;
const MAX_HYPOTHESES: usize = 300;
const MIN_SIDE: f32 = 20.0;

/// x' = a x - b y + tx, y' = b x + a y + ty. Scale is hypot(a, b), rotation atan2(b, a).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similarity {
    pub a: f64,
    pub b: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Similarity {
    pub const IDENTITY: Similarity = Similarity { a: 1.0, b: 0.0, tx: 0.0, ty: 0.0 };
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) { (self.a * x - self.b * y + self.tx, self.b * x + self.a * y + self.ty) }
    pub fn scale(&self) -> f64 { self.a.hypot(self.b) }
    pub fn rotation_deg(&self) -> f64 { self.b.atan2(self.a).to_degrees() }
    pub fn inverse(&self) -> Similarity {
        let d = self.a * self.a + self.b * self.b;
        let (ia, ib) = (self.a / d, -self.b / d);
        Similarity { a: ia, b: ib, tx: -(ia * self.tx - ib * self.ty), ty: -(ib * self.tx + ia * self.ty) }
    }
}

/// Least-squares similarity taking each `.0` to its `.1`; with `allow_scale` false the scale is 1.
pub fn fit(pairs: &[((f64, f64), (f64, f64))], allow_scale: bool) -> Option<Similarity> {
    if pairs.len() < 2 {
        return None;
    }
    let n = pairs.len() as f64;
    let (mut sx, mut sy, mut dx, mut dy) = (0.0, 0.0, 0.0, 0.0);
    for ((x, y), (u, v)) in pairs {
        sx += x;
        sy += y;
        dx += u;
        dy += v;
    }
    let (sx, sy, dx, dy) = (sx / n, sy / n, dx / n, dy / n);
    let (mut na, mut nb, mut den) = (0.0, 0.0, 0.0);
    for ((x, y), (u, v)) in pairs {
        let (x, y, u, v) = (x - sx, y - sy, u - dx, v - dy);
        na += x * u + y * v;
        nb += x * v - y * u;
        den += x * x + y * y;
    }
    if den <= 1e-12 {
        return None;
    }
    let norm = na.hypot(nb);
    if norm <= 1e-12 {
        return None;
    }
    let s = if allow_scale { norm / den } else { 1.0 };
    let (a, b) = (s * na / norm, s * nb / norm);
    Some(Similarity { a, b, tx: dx - (a * sx - b * sy), ty: dy - (b * sx + a * sy) })
}

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    r1: f32,
    r2: f32,
    /// Vertex indices, ordered by the rank of the side opposite (shortest, middle, longest).
    v: [u16; 3],
}

/// Triangles of the brightest stars, sorted by `r1` for the search.
pub fn triangles(stars: &[Star]) -> Vec<Tri> {
    let m = stars.len().min(TRI_STARS);
    let mut out = Vec::new();
    let d = |i: usize, j: usize| (stars[i].x - stars[j].x).hypot(stars[i].y - stars[j].y);
    for i in 0..m {
        for j in i + 1..m {
            for k in j + 1..m {
                // side opposite each vertex
                let mut s = [(d(j, k), i), (d(i, k), j), (d(i, j), k)];
                s.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let c = s[2].0;
                if c < MIN_SIDE || s[0].0 < 0.1 * c {
                    continue;
                }
                out.push(Tri { r1: s[0].0 / c, r2: s[1].0 / c, v: [s[0].1 as u16, s[1].1 as u16, s[2].1 as u16] });
            }
        }
    }
    out.sort_by(|a, b| a.r1.total_cmp(&b.r1).then(a.r2.total_cmp(&b.r2)).then(a.v.cmp(&b.v)));
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Match {
    pub transform: Similarity,
    pub inliers: usize,
    /// Root mean square of the inlier residuals, in pixels.
    pub rms: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct MatchParams {
    pub tol: f64,
    pub allow_scale: bool,
    pub max_scale_dev: f64,
}

fn score(t: &Similarity, frame: &[Star], reference: &[Star], tol: f64) -> (usize, f64, Vec<((f64, f64), (f64, f64))>) {
    let mut pairs = Vec::new();
    let mut sq = 0.0;
    for f in frame {
        let (x, y) = t.apply(f.x as f64, f.y as f64);
        let mut best = (f64::MAX, 0usize);
        for (i, r) in reference.iter().enumerate() {
            let dd = (r.x as f64 - x).hypot(r.y as f64 - y);
            if dd < best.0 {
                best = (dd, i);
            }
        }
        if best.0 <= tol {
            let r = &reference[best.1];
            pairs.push(((f.x as f64, f.y as f64), (r.x as f64, r.y as f64)));
            sq += best.0 * best.0;
        }
    }
    (pairs.len(), sq, pairs)
}

/// Find the transform taking `frame` star positions to `reference` positions. `Err(best_inliers)` when no proposal got
/// `min_matches` stars to agree.
pub fn find(reference: &[Star], ref_tris: &[Tri], frame: &[Star], p: &MatchParams, min_matches: usize) -> Result<Match, usize> {
    let ftris = triangles(frame);
    let mut hyp: Vec<(f32, usize, usize)> = Vec::new();
    for (fi, f) in ftris.iter().enumerate() {
        let lo = ref_tris.partition_point(|t| t.r1 < f.r1 - TRI_TOL);
        for (ri, r) in ref_tris[lo..].iter().enumerate() {
            if r.r1 > f.r1 + TRI_TOL {
                break;
            }
            if (r.r2 - f.r2).abs() <= TRI_TOL {
                hyp.push((((r.r1 - f.r1).powi(2) + (r.r2 - f.r2).powi(2)).sqrt(), fi, lo + ri));
            }
        }
    }
    hyp.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    hyp.truncate(MAX_HYPOTHESES);
    let mut best: Option<(usize, f64, Similarity)> = None;
    for (_, fi, ri) in hyp {
        let (ft, rt) = (&ftris[fi], &ref_tris[ri]);
        let pr: Vec<_> = (0..3)
            .map(|k| {
                let (f, r) = (&frame[ft.v[k] as usize], &reference[rt.v[k] as usize]);
                ((f.x as f64, f.y as f64), (r.x as f64, r.y as f64))
            })
            .collect();
        let Some(t0) = fit(&pr, true) else { continue };
        if !p.allow_scale && (t0.scale() - 1.0).abs() > p.max_scale_dev {
            continue;
        }
        if p.allow_scale && (t0.scale() - 1.0).abs() > 0.5 {
            continue;
        }
        let Some(t) = (if p.allow_scale { Some(t0) } else { fit(&pr, false) }) else { continue };
        let (n, sq, _) = score(&t, frame, reference, p.tol);
        if best.map_or(true, |(bn, bsq, _)| n > bn || (n == bn && sq < bsq)) {
            best = Some((n, sq, t));
        }
    }
    let Some((n0, _, mut t)) = best else { return Err(0) };
    if n0 < min_matches {
        return Err(n0);
    }
    let mut last = (n0, 0.0);
    for _ in 0..3 {
        let (_, _, pairs) = score(&t, frame, reference, p.tol);
        let Some(nt) = fit(&pairs, p.allow_scale) else { break };
        t = nt;
        let (n, sq, _) = score(&t, frame, reference, p.tol);
        last = (n, sq);
    }
    if last.0 < min_matches {
        return Err(last.0);
    }
    Ok(Match { transform: t, inliers: last.0, rms: (last.1 / last.0 as f64).sqrt() })
}
