//! The core: points → track zone → start/finish gate → laps, motos, partials, sectors, confidence,
//! and matching against known tracks. Deterministic: same points + same tracks = same result.
//!
//! Line detection works on *crossings*, not on point density: a candidate gate is placed every
//! few metres along the trace, perpendicular to the riding direction, and the whole trace is
//! intersected with it. The winner is the candidate with the most lap-like crossing intervals,
//! tie-broken towards fast straights. This is robust at 1 Hz, where points are 10–15 m apart.
// Parallel per-point arrays (t, p, v, on_loop) are indexed together on purpose.
#![allow(clippy::needless_range_loop)]
use crate::geo::{Projection, Xy, dist_to_seg, seg_intersect};
use crate::model::{ActivityType, Gate, LatLon, Point};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Per-activity thresholds. Motocross is tuned and tested; others are sensible defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Crossings closer than this are one crossing (and no lap is shorter).
    pub min_lap_s: f64,
    /// Below this speed the rider is standing.
    pub stop_speed: f64,
    /// Standing longer than this inside a lap = pit stop (lap is partial).
    pub pit_stop_s: f64,
    /// Standing / off-track / recording gap longer than this splits motos.
    pub moto_gap_s: f64,
    /// Half length of the stored gate: track width plus GPS margin on each side.
    pub gate_half_m: f64,
    /// Half length used while searching for the gate (short, to avoid neighbouring lanes).
    pub detect_half_m: f64,
    /// A point within this distance of the reference lap is on the loop.
    pub corridor_m: f64,
    /// Spacing of gate candidates along the trace.
    pub cand_step_m: f64,
    /// Off-loop time inside a lap above this makes it partial.
    pub off_loop_s: f64,
    pub slow_factor: f64,
    pub fast_factor: f64,
}

impl Profile {
    pub fn for_activity(a: ActivityType) -> Profile {
        let mx = Profile {
            min_lap_s: 20.0,
            stop_speed: 1.5,
            pit_stop_s: 20.0,
            moto_gap_s: 60.0,
            gate_half_m: 10.0,
            detect_half_m: 6.0,
            corridor_m: 15.0,
            cand_step_m: 8.0,
            off_loop_s: 5.0,
            slow_factor: 1.5,
            fast_factor: 0.7,
        };
        match a {
            ActivityType::Motocross | ActivityType::Driving | ActivityType::Other => mx,
            ActivityType::Mtb => Profile {
                min_lap_s: 10.0,
                stop_speed: 1.0,
                ..mx
            },
            ActivityType::Cycling => Profile {
                min_lap_s: 15.0,
                stop_speed: 1.0,
                ..mx
            },
            ActivityType::Running | ActivityType::Walking | ActivityType::Hiking => Profile {
                min_lap_s: 20.0,
                stop_speed: 0.5,
                corridor_m: 10.0,
                cand_step_m: 5.0,
                ..mx
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapKind {
    Complete,
    Out,
    In,
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    PitStop,
    OffLoop,
    TooSlow,
    TooFast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lap {
    /// 1-based over all entries of the ride (out/in laps included).
    pub idx: usize,
    pub moto: usize,
    pub start_s: f64,
    pub end_s: f64,
    pub duration_s: f64,
    pub kind: LapKind,
    pub reason: Option<Reason>,
    pub sectors_s: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moto {
    pub moto: usize,
    pub start_s: f64,
    pub end_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub entry_s: f64,
    pub exit_s: f64,
}

/// A stored track as the pipeline needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownTrack {
    pub id: i64,
    pub gate: Gate,
    pub shape: Vec<LatLon>,
    pub length_m: f64,
    pub entry: Option<LatLon>,
    pub exit: Option<LatLon>,
    pub zone_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub gate: Option<Gate>,
    pub laps: Vec<Lap>,
    pub motos: Vec<Moto>,
    pub zone: Option<Zone>,
    pub confidence: f64,
    /// Reference lap resampled to [`SHAPE_N`] points (the track's shape).
    pub shape: Vec<LatLon>,
    pub length_m: f64,
    pub theoretical_best_s: Option<f64>,
    pub duration_s: f64,
    pub distance_m: f64,
}

impl Analysis {
    pub fn complete_laps(&self) -> impl Iterator<Item = &Lap> {
        self.laps.iter().filter(|l| l.kind == LapKind::Complete)
    }
    pub fn best_lap(&self) -> Option<&Lap> {
        self.complete_laps()
            .min_by(|a, b| a.duration_s.total_cmp(&b.duration_s))
    }
    pub fn has_laps(&self) -> bool {
        self.complete_laps().next().is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TrackDecision {
    /// Matched a known track (its gate was used).
    Existing { id: i64, mean_m: f64, p95_m: f64 },
    /// A loop was found that matches no known track.
    New,
    /// No loop (road run, bike tour, too few laps).
    None,
}

#[derive(Debug, Clone)]
pub struct Processed {
    pub analysis: Analysis,
    pub track: TrackDecision,
    /// True when the user should confirm entry/exit (low confidence, track not yet confirmed).
    pub needs_confirm: bool,
}

pub const SHAPE_N: usize = 200;
/// Confidence below this asks the user to confirm the zone.
pub const CONFIRM_BELOW: f64 = 0.7;
/// Shape match tolerances: mean and 95th percentile distance between loops, length ratio.
pub const MATCH_MEAN_M: f64 = 5.0;
pub const MATCH_P95_M: f64 = 15.0;
pub const MATCH_LEN: f64 = 0.05;

// ------------------------------------------------------------------------------------ internals

struct Trace {
    t: Vec<f64>,
    p: Vec<Xy>,
    v: Vec<f64>,
    /// cumulative distance
    d: Vec<f64>,
    pr: Projection,
}

impl Trace {
    fn new(points: &[Point], pr: Projection) -> Trace {
        let p: Vec<Xy> = points
            .iter()
            .map(|q| {
                pr.fwd(LatLon {
                    lat: q.lat,
                    lon: q.lon,
                })
            })
            .collect();
        let mut d = vec![0.0; p.len()];
        for i in 1..p.len() {
            d[i] = d[i - 1] + p[i].dist(p[i - 1]);
        }
        Trace {
            t: points.iter().map(|q| q.t).collect(),
            v: points.iter().map(|q| q.speed).collect(),
            p,
            d,
            pr,
        }
    }
    fn len(&self) -> usize {
        self.p.len()
    }
    /// Index of the first point at or after cumulative distance `dist`.
    fn idx_at_dist(&self, dist: f64) -> usize {
        self.d.partition_point(|&x| x < dist).min(self.len() - 1)
    }
    /// Interpolated position at cumulative distance `dist`.
    fn pos_at_dist(&self, dist: f64) -> Xy {
        let i = self
            .d
            .partition_point(|&x| x < dist)
            .clamp(1, self.len() - 1);
        let seg = self.d[i] - self.d[i - 1];
        let f = if seg > 0.0 {
            ((dist - self.d[i - 1]) / seg).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.p[i - 1].add(self.p[i].sub(self.p[i - 1]).scale(f))
    }
    /// Travel direction around index i, from ±`span` metres along the trace.
    fn heading(&self, i: usize, span: f64) -> Xy {
        let a = self.idx_at_dist(self.d[i] - span);
        let b = self.idx_at_dist(self.d[i] + span);
        self.p[b].sub(self.p[a]).norm()
    }
}

/// Uniform grid over segments i→i+1 for fast gate queries.
struct SegGrid {
    cell: f64,
    map: HashMap<(i32, i32), Vec<u32>>,
}

impl SegGrid {
    fn new(tr: &Trace, cell: f64) -> SegGrid {
        let mut map: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for i in 0..tr.len().saturating_sub(1) {
            let (a, b) = (tr.p[i], tr.p[i + 1]);
            let (x0, x1) = (
                (a.x.min(b.x) / cell).floor() as i32,
                (a.x.max(b.x) / cell).floor() as i32,
            );
            let (y0, y1) = (
                (a.y.min(b.y) / cell).floor() as i32,
                (a.y.max(b.y) / cell).floor() as i32,
            );
            if (x1 - x0) > 50 || (y1 - y0) > 50 {
                continue; // recording gap jump; never a real crossing
            }
            for x in x0..=x1 {
                for y in y0..=y1 {
                    map.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        SegGrid { cell, map }
    }
    fn query(&self, a: Xy, b: Xy) -> Vec<u32> {
        let c = self.cell;
        let (x0, x1) = (
            (a.x.min(b.x) / c).floor() as i32,
            (a.x.max(b.x) / c).floor() as i32,
        );
        let (y0, y1) = (
            (a.y.min(b.y) / c).floor() as i32,
            (a.y.max(b.y) / c).floor() as i32,
        );
        let mut out = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                if let Some(v) = self.map.get(&(x, y)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Gate in local metres. `n` is the riding direction (normal of a→b, to its left).
#[derive(Debug, Clone, Copy)]
struct XyGate {
    a: Xy,
    b: Xy,
    n: Xy,
}

impl XyGate {
    fn centred(c: Xy, heading: Xy, half: f64) -> XyGate {
        let along = Xy::new(heading.y, -heading.x); // heading rotated -90°
        XyGate {
            a: c.sub(along.scale(half)),
            b: c.add(along.scale(half)),
            n: heading,
        }
    }
    fn from_gate(g: &Gate, pr: &Projection) -> XyGate {
        let (a, b) = (pr.fwd(g.a), pr.fwd(g.b));
        XyGate {
            a,
            b,
            n: b.sub(a).perp().norm(),
        }
    }
    fn to_gate(self, pr: &Projection) -> Gate {
        Gate {
            a: pr.inv(self.a),
            b: pr.inv(self.b),
        }
    }
    fn centre(&self) -> Xy {
        self.a.add(self.b).scale(0.5)
    }
    fn with_half(&self, half: f64) -> XyGate {
        XyGate::centred(self.centre(), self.n, half)
    }
}

/// Times at which the trace crosses the gate in the riding direction, debounced by `min_sep`.
fn crossings(
    tr: &Trace,
    grid: &SegGrid,
    g: &XyGate,
    min_sep: f64,
    window: Option<(f64, f64)>,
) -> Vec<f64> {
    // (time, distance along trace)
    let mut raw: Vec<(f64, f64)> = Vec::new();
    for i in grid.query(g.a, g.b) {
        let i = i as usize;
        let (p1, p2) = (tr.p[i], tr.p[i + 1]);
        let dir = p2.sub(p1);
        // must ride through the gate roughly along its direction (±60°), not across or backwards
        if dir.norm().dot(g.n) <= 0.5 {
            continue;
        }
        if let Some((f, _)) = seg_intersect(p1, p2, g.a, g.b) {
            let t = tr.t[i] + f * (tr.t[i + 1] - tr.t[i]);
            if let Some((w0, w1)) = window
                && (t <= w0 || t >= w1)
            {
                continue;
            }
            raw.push((t, tr.d[i] + f * (tr.d[i + 1] - tr.d[i])));
        }
    }
    raw.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Consistency: the path 25 m before and after a real lap crossing looks like the other
    // passes. A walk-in from the parking lot that happens to cross the line does not.
    if window.is_none() && raw.len() >= 3 {
        let pre: Vec<Xy> = raw.iter().map(|&(_, d)| tr.pos_at_dist(d - 25.0)).collect();
        let post: Vec<Xy> = raw.iter().map(|&(_, d)| tr.pos_at_dist(d + 25.0)).collect();
        let med = |v: &[Xy]| {
            Xy::new(
                median(&v.iter().map(|p| p.x).collect::<Vec<_>>()).unwrap(),
                median(&v.iter().map(|p| p.y).collect::<Vec<_>>()).unwrap(),
            )
        };
        let (mp, mq) = (med(&pre), med(&post));
        raw = raw
            .into_iter()
            .zip(pre.iter().zip(&post))
            .filter(|(_, (a, b))| a.dist(mp) <= 10.0 && b.dist(mq) <= 10.0)
            .map(|(r, _)| r)
            .collect();
    }
    let mut deb: Vec<f64> = Vec::with_capacity(raw.len());
    for (t, _) in raw {
        if deb.last().is_none_or(|&l| t - l >= min_sep) {
            deb.push(t);
        }
    }
    deb
}

fn median(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    Some(if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    })
}

/// Count of consecutive-crossing intervals that look like laps (within 0.6–1.6× the median).
fn regular_laps(cr: &[f64]) -> usize {
    let iv: Vec<f64> = cr.windows(2).map(|w| w[1] - w[0]).collect();
    let Some(m) = median(&iv) else { return 0 };
    iv.iter().filter(|&&x| x >= 0.6 * m && x <= 1.6 * m).count()
}

/// Find the start/finish gate on a ride with no known track.
fn detect_gate(tr: &Trace, grid: &SegGrid, pf: &Profile) -> Option<XyGate> {
    if tr.len() < 10 {
        return None;
    }
    let total = *tr.d.last().unwrap();
    let step = pf.cand_step_m.max(total / 6000.0);
    let mut best: Option<(usize, f64, XyGate)> = None;
    let mut next = 0.0;
    for i in 0..tr.len() {
        if tr.d[i] < next {
            continue;
        }
        next = tr.d[i] + step;
        if tr.v[i] < 2.0 * pf.stop_speed {
            continue;
        }
        let h = tr.heading(i, 8.0);
        if h.len() < 0.5 {
            continue;
        }
        let g = XyGate::centred(tr.p[i], h, pf.detect_half_m);
        let cr = crossings(tr, grid, &g, pf.min_lap_s, None);
        if cr.len() < 3 {
            continue;
        }
        let reg = regular_laps(&cr);
        if reg < 2 {
            continue;
        }
        // quality: fast and straight here
        let straight = tr
            .heading(i, 20.0)
            .dot(tr.heading(tr.idx_at_dist(tr.d[i] + 20.0), 20.0))
            .max(0.0);
        let q = tr.v[i] * straight;
        let better = match &best {
            None => true,
            Some((r, bq, _)) => reg > *r || (reg == *r && q > *bq),
        };
        if better {
            best = Some((reg, q, g));
        }
    }
    let (_, _, g) = best?;
    // Widen to the stored gate length unless that picks up a neighbouring lane.
    let base = crossings(tr, grid, &g, pf.min_lap_s, None).len();
    let mut half = pf.gate_half_m;
    while half > pf.detect_half_m {
        let w = g.with_half(half);
        if crossings(tr, grid, &w, pf.min_lap_s, None).len() == base
            && !self_overlap(tr, grid, &w, pf)
        {
            return Some(w);
        }
        half -= 1.0;
    }
    Some(g)
}

/// True if any lap-pass crosses the gate segment twice within a short time (lane doubling).
fn self_overlap(tr: &Trace, grid: &SegGrid, g: &XyGate, pf: &Profile) -> bool {
    let raw = crossings(tr, grid, g, 0.0, None);
    raw.windows(2)
        .any(|w| w[1] - w[0] > 2.0 && w[1] - w[0] < pf.min_lap_s)
}

/// Spans of time to treat as breaks (standing, off-track, recording gaps) longer than moto_gap.
fn breaks(tr: &Trace, on_loop: Option<&[bool]>, pf: &Profile) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let n = tr.len();
    // standing
    let mut run_start: Option<usize> = None;
    for i in 0..=n {
        let still = i < n && tr.v[i] < pf.stop_speed;
        match (still, run_start) {
            (true, None) => run_start = Some(i),
            (false, Some(s)) => {
                let e = i - 1;
                if tr.t[e] - tr.t[s] > pf.moto_gap_s {
                    out.push((tr.t[s], tr.t[e]));
                }
                run_start = None;
            }
            _ => {}
        }
    }
    // recording gaps
    for i in 1..n {
        if tr.t[i] - tr.t[i - 1] > pf.moto_gap_s {
            out.push((tr.t[i - 1], tr.t[i]));
        }
    }
    // off the loop
    if let Some(ol) = on_loop {
        let mut s: Option<usize> = None;
        for i in 0..=n {
            let off = i < n && !ol[i];
            match (off, s) {
                (true, None) => s = Some(i),
                (false, Some(a)) => {
                    let e = i - 1;
                    if tr.t[e] - tr.t[a] > pf.moto_gap_s {
                        out.push((tr.t[a], tr.t[e]));
                    }
                    s = None;
                }
                _ => {}
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in out {
        match merged.last_mut() {
            Some(m) if a <= m.1 + 1.0 => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// Distance lookup to a reference polyline.
struct PolyIndex {
    pts: Vec<Xy>,
    cell: f64,
    map: HashMap<(i32, i32), Vec<u32>>,
}

impl PolyIndex {
    fn new(poly: &[Xy], cell: f64) -> PolyIndex {
        let mut map: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, w) in poly.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let (x0, x1) = (
                (a.x.min(b.x) / cell).floor() as i32,
                (a.x.max(b.x) / cell).floor() as i32,
            );
            let (y0, y1) = (
                (a.y.min(b.y) / cell).floor() as i32,
                (a.y.max(b.y) / cell).floor() as i32,
            );
            for x in x0..=x1 {
                for y in y0..=y1 {
                    map.entry((x, y)).or_default().push(i as u32);
                }
            }
        }
        PolyIndex {
            pts: poly.to_vec(),
            cell,
            map,
        }
    }
    /// Distance to the polyline, capped at `cap` (returns cap+ when farther).
    fn dist(&self, p: Xy, cap: f64) -> f64 {
        let r = (cap / self.cell).ceil() as i32;
        let (cx, cy) = (
            (p.x / self.cell).floor() as i32,
            (p.y / self.cell).floor() as i32,
        );
        let mut best = f64::INFINITY;
        for x in cx - r..=cx + r {
            for y in cy - r..=cy + r {
                if let Some(v) = self.map.get(&(x, y)) {
                    for &i in v {
                        let i = i as usize;
                        best = best.min(dist_to_seg(p, self.pts[i], self.pts[i + 1]));
                    }
                }
            }
        }
        best
    }
}

/// Resample a polyline to `n` points evenly spaced by arc length.
fn resample(poly: &[Xy], n: usize) -> Vec<Xy> {
    if poly.len() < 2 {
        return poly.to_vec();
    }
    let mut cum = vec![0.0];
    for w in poly.windows(2) {
        cum.push(cum.last().unwrap() + w[0].dist(w[1]));
    }
    let total = *cum.last().unwrap();
    (0..n)
        .map(|k| {
            let s = total * k as f64 / (n - 1) as f64;
            let i = cum.partition_point(|&c| c < s).clamp(1, poly.len() - 1);
            let seg = cum[i] - cum[i - 1];
            let f = if seg > 0.0 {
                (s - cum[i - 1]) / seg
            } else {
                0.0
            };
            poly[i - 1].add(poly[i].sub(poly[i - 1]).scale(f))
        })
        .collect()
}

fn poly_len(p: &[Xy]) -> f64 {
    p.windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// Mean and 95th percentile of the symmetric point-to-polyline distance between two shapes.
pub fn shape_distance(a: &[LatLon], b: &[LatLon]) -> Option<(f64, f64, f64)> {
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    let pr = Projection::new(a[0]);
    let ax: Vec<Xy> = a.iter().map(|&p| pr.fwd(p)).collect();
    let bx: Vec<Xy> = b.iter().map(|&p| pr.fwd(p)).collect();
    let (ia, ib) = (PolyIndex::new(&ax, 25.0), PolyIndex::new(&bx, 25.0));
    let mut d: Vec<f64> = ax.iter().map(|&p| ib.dist(p, 200.0).min(1e4)).collect();
    d.extend(bx.iter().map(|&p| ia.dist(p, 200.0).min(1e4)));
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    d.sort_by(f64::total_cmp);
    let p95 = d[((d.len() as f64 * 0.95) as usize).min(d.len() - 1)];
    let ratio = poly_len(&ax) / poly_len(&bx).max(1e-9);
    Some((mean, p95, ratio))
}

/// Laps etc. for a fixed gate. None when there are fewer than two crossings.
fn analyze_with_gate(
    tr: &Trace,
    grid: &SegGrid,
    gate: &XyGate,
    pf: &Profile,
    entry: Option<Xy>,
    exit: Option<Xy>,
) -> Option<Analysis> {
    let cr = crossings(tr, grid, gate, pf.min_lap_s, None);
    if cr.len() < 2 {
        return None;
    }
    // Reference lap: a lap-like interval without a break, closest to the median.
    let br0 = breaks(tr, None, pf);
    let in_break = |a: f64, b: f64, br: &[(f64, f64)]| br.iter().any(|&(s, e)| s < b && e > a);
    let cands: Vec<(f64, f64)> = cr
        .windows(2)
        .map(|w| (w[0], w[1]))
        .filter(|&(a, b)| !in_break(a, b, &br0))
        .collect();
    let med = median(&cands.iter().map(|(a, b)| b - a).collect::<Vec<_>>())?;
    let &(r0, r1) = cands.iter().min_by(|x, y| {
        ((x.1 - x.0) - med)
            .abs()
            .total_cmp(&((y.1 - y.0) - med).abs())
    })?;
    let ref_poly: Vec<Xy> = (0..tr.len())
        .filter(|&i| tr.t[i] >= r0 && tr.t[i] <= r1)
        .map(|i| tr.p[i])
        .collect();
    if ref_poly.len() < 3 {
        return None;
    }
    let dense = resample(
        &ref_poly,
        (poly_len(&ref_poly) / 2.0).ceil().max(3.0) as usize,
    );
    let idx = PolyIndex::new(&dense, 20.0);
    let on_loop: Vec<bool> =
        tr.p.iter()
            .map(|&p| idx.dist(p, pf.corridor_m) <= pf.corridor_m)
            .collect();
    let br = breaks(tr, Some(&on_loop), pf);

    // Active spans between breaks.
    let (t_first, t_last) = (tr.t[0], *tr.t.last().unwrap());
    let mut spans = Vec::new();
    let mut s = t_first;
    for &(a, b) in &br {
        if a > s {
            spans.push((s, a));
        }
        s = b;
    }
    if t_last > s {
        spans.push((s, t_last));
    }
    let idx_of = |t: f64| tr.t.partition_point(|&x| x < t).min(tr.len() - 1);
    let near = |p: Option<Xy>, a: f64, b: f64, forward: bool| -> Option<f64> {
        let p = p?;
        let (i0, i1) = (idx_of(a), idx_of(b));
        let mut it: Box<dyn Iterator<Item = usize>> = if forward {
            Box::new(i0..=i1)
        } else {
            Box::new((i0..=i1).rev())
        };
        it.find(|&i| tr.p[i].dist(p) <= 15.0).map(|i| tr.t[i])
    };

    let mut laps = Vec::new();
    let mut motos = Vec::new();
    let mut zone: Option<Zone> = None;
    for &(s0, s1) in &spans {
        let c: Vec<f64> = cr.iter().copied().filter(|&t| t > s0 && t < s1).collect();
        if c.is_empty() {
            continue;
        }
        let moto = motos.len() + 1;
        // entry: earliest on-loop point continuously before the first crossing (≤3 s gaps)
        let mut j = idx_of(c[0]).saturating_sub(1);
        let mut entry_t = tr.t[j];
        let mut gap_start: Option<f64> = None;
        while j > 0 && tr.t[j] > s0 {
            if on_loop[j] {
                entry_t = tr.t[j];
                gap_start = None;
            } else {
                let gs = *gap_start.get_or_insert(tr.t[j]);
                if gs - tr.t[j] > 3.0 {
                    break;
                }
            }
            j -= 1;
        }
        if moto == 1
            && let Some(t) = near(entry, s0, c[0], true)
        {
            entry_t = t;
        }
        let mut k = idx_of(*c.last().unwrap());
        let mut exit_t = tr.t[k];
        gap_start = None;
        while k + 1 < tr.len() && tr.t[k] < s1 {
            if on_loop[k] {
                exit_t = tr.t[k];
                gap_start = None;
            } else {
                let gs = *gap_start.get_or_insert(tr.t[k]);
                if tr.t[k] - gs > 3.0 {
                    break;
                }
            }
            k += 1;
        }
        if let Some(t) = near(exit, *c.last().unwrap(), s1, false) {
            exit_t = t;
        }
        motos.push(Moto {
            moto,
            start_s: entry_t.min(c[0]),
            end_s: exit_t.max(*c.last().unwrap()),
        });
        zone = Some(match zone {
            None => Zone {
                entry_s: entry_t,
                exit_s: exit_t,
            },
            Some(z) => Zone {
                entry_s: z.entry_s,
                exit_s: exit_t,
            },
        });
        let push = |laps: &mut Vec<Lap>, a: f64, b: f64, kind: LapKind| {
            laps.push(Lap {
                idx: laps.len() + 1,
                moto,
                start_s: a,
                end_s: b,
                duration_s: b - a,
                kind,
                reason: None,
                sectors_s: None,
            })
        };
        if c[0] - entry_t > 1.0 {
            push(&mut laps, entry_t, c[0], LapKind::Out);
        }
        for w in c.windows(2) {
            push(&mut laps, w[0], w[1], LapKind::Complete);
        }
        if exit_t - c.last().unwrap() > 1.0 {
            push(&mut laps, *c.last().unwrap(), exit_t, LapKind::In);
        }
    }

    // Partial laps: pit stops, off-loop, then too slow / too fast against the median.
    for lap in laps.iter_mut().filter(|l| l.kind == LapKind::Complete) {
        let (i0, i1) = (idx_of(lap.start_s), idx_of(lap.end_s));
        let mut still = 0.0f64;
        let mut still_max = 0.0f64;
        let mut off = 0.0f64;
        for i in i0.max(1)..=i1 {
            let dt = tr.t[i] - tr.t[i - 1];
            if tr.v[i] < pf.stop_speed {
                still += dt;
                still_max = still_max.max(still);
            } else {
                still = 0.0;
            }
            if !on_loop[i] {
                off += dt;
            }
        }
        if still_max > pf.pit_stop_s {
            lap.kind = LapKind::Partial;
            lap.reason = Some(Reason::PitStop);
        } else if off > pf.off_loop_s {
            lap.kind = LapKind::Partial;
            lap.reason = Some(Reason::OffLoop);
        }
    }
    let durs: Vec<f64> = laps
        .iter()
        .filter(|l| l.kind == LapKind::Complete)
        .map(|l| l.duration_s)
        .collect();
    if let Some(m) = median(&durs) {
        for lap in laps.iter_mut().filter(|l| l.kind == LapKind::Complete) {
            if lap.duration_s > pf.slow_factor * m {
                lap.kind = LapKind::Partial;
                lap.reason = Some(Reason::TooSlow);
            } else if lap.duration_s < pf.fast_factor * m {
                lap.kind = LapKind::Partial;
                lap.reason = Some(Reason::TooFast);
            }
        }
    }

    // Sectors: 3 split gates at 25/50/75 % of the reference lap.
    let ref_len = poly_len(&dense);
    let rtr_cum: Vec<f64> = std::iter::once(0.0)
        .chain(dense.windows(2).scan(0.0, |acc, w| {
            *acc += w[0].dist(w[1]);
            Some(*acc)
        }))
        .collect();
    let at = |s: f64| -> (Xy, Xy) {
        let i = rtr_cum
            .partition_point(|&c| c < s)
            .clamp(1, dense.len() - 1);
        let a = rtr_cum
            .partition_point(|&c| c < s - 8.0)
            .min(dense.len() - 1);
        let b = rtr_cum
            .partition_point(|&c| c < s + 8.0)
            .min(dense.len() - 1);
        (dense[i], dense[b].sub(dense[a]).norm())
    };
    let splits: Vec<XyGate> = [0.25, 0.5, 0.75]
        .iter()
        .map(|f| {
            let (c, h) = at(ref_len * f);
            XyGate::centred(c, h, pf.gate_half_m)
        })
        .collect();
    let mut best_sec = [f64::INFINITY; 4];
    let mut any_sec = false;
    for lap in laps.iter_mut().filter(|l| l.kind == LapKind::Complete) {
        let ts: Vec<Option<f64>> = splits
            .iter()
            .zip([0.25, 0.5, 0.75])
            .map(|(g, f)| {
                let expect = lap.start_s + f * lap.duration_s;
                crossings(tr, grid, g, 0.0, Some((lap.start_s, lap.end_s)))
                    .into_iter()
                    .min_by(|a, b| (a - expect).abs().total_cmp(&(b - expect).abs()))
            })
            .collect();
        if let [Some(a), Some(b), Some(c)] = ts[..]
            && lap.start_s < a
            && a < b
            && b < c
            && c < lap.end_s
        {
            let sec = vec![a - lap.start_s, b - a, c - b, lap.end_s - c];
            for (k, s) in sec.iter().enumerate() {
                best_sec[k] = best_sec[k].min(*s);
            }
            any_sec = true;
            lap.sectors_s = Some(sec);
        }
    }
    let best_complete = laps
        .iter()
        .filter(|l| l.kind == LapKind::Complete)
        .map(|l| l.duration_s)
        .fold(f64::INFINITY, f64::min);
    let theoretical_best_s = any_sec.then(|| best_sec.iter().sum::<f64>().min(best_complete));

    // Confidence: enough laps, consistent laps, time between crossings spent on the loop.
    let complete: Vec<f64> = laps
        .iter()
        .filter(|l| l.kind == LapKind::Complete)
        .map(|l| l.duration_s)
        .collect();
    let c_laps = (complete.len() as f64 / 3.0).min(1.0);
    let c_cons = if complete.len() >= 2 {
        let m = complete.iter().sum::<f64>() / complete.len() as f64;
        let sd =
            (complete.iter().map(|x| (x - m).powi(2)).sum::<f64>() / complete.len() as f64).sqrt();
        (1.0 - (sd / m) / 0.25).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (mut on_n, mut all_n) = (0usize, 0usize);
    for l in laps
        .iter()
        .filter(|l| l.kind != LapKind::Out && l.kind != LapKind::In)
    {
        for i in idx_of(l.start_s)..idx_of(l.end_s) {
            if !br.iter().any(|&(a, b)| tr.t[i] >= a && tr.t[i] <= b) {
                all_n += 1;
                on_n += on_loop[i] as usize;
            }
        }
    }
    let c_zone = if all_n > 0 {
        on_n as f64 / all_n as f64
    } else {
        0.0
    };
    let confidence = (0.4 * c_laps + 0.3 * c_cons + 0.3 * c_zone).clamp(0.0, 1.0);

    let shape = resample(&ref_poly, SHAPE_N)
        .into_iter()
        .map(|p| tr.pr.inv(p))
        .collect();
    Some(Analysis {
        gate: Some(gate.to_gate(&tr.pr)),
        laps,
        motos,
        zone,
        confidence,
        shape,
        length_m: poly_len(&ref_poly),
        theoretical_best_s,
        duration_s: t_last - t_first,
        distance_m: *tr.d.last().unwrap(),
    })
}

fn no_laps(tr: &Trace) -> Analysis {
    Analysis {
        gate: None,
        laps: vec![],
        motos: vec![],
        zone: None,
        confidence: 0.0,
        shape: vec![],
        length_m: 0.0,
        theoretical_best_s: None,
        duration_s: tr.t.last().copied().unwrap_or(0.0) - tr.t.first().copied().unwrap_or(0.0),
        distance_m: tr.d.last().copied().unwrap_or(0.0),
    }
}

/// Analyse a ride: try the known tracks first (their stored gate), else find a new loop.
/// `candidates` should be the tracks of the venue the ride is at (pre-filtered by the caller).
pub fn process(points: &[Point], activity: ActivityType, candidates: &[KnownTrack]) -> Processed {
    let pf = Profile::for_activity(activity);
    if points.len() < 2 {
        let pr = Projection::new(LatLon { lat: 0.0, lon: 0.0 });
        return Processed {
            analysis: no_laps(&Trace::new(&[], pr)),
            track: TrackDecision::None,
            needs_confirm: false,
        };
    }
    let pr = Projection::new(LatLon {
        lat: points[0].lat,
        lon: points[0].lon,
    });
    let tr = Trace::new(points, pr);
    let grid = SegGrid::new(&tr, 20.0);

    let mut best: Option<(f64, f64, &KnownTrack, Analysis)> = None;
    for kt in candidates {
        let g = XyGate::from_gate(&kt.gate, &pr);
        let Some(a) = analyze_with_gate(
            &tr,
            &grid,
            &g,
            &pf,
            kt.entry.map(|e| pr.fwd(e)),
            kt.exit.map(|e| pr.fwd(e)),
        ) else {
            continue;
        };
        if !a.has_laps() {
            continue;
        }
        let Some((mean, p95, ratio)) = shape_distance(&a.shape, &kt.shape) else {
            continue;
        };
        if mean <= MATCH_MEAN_M
            && p95 <= MATCH_P95_M
            && (ratio - 1.0).abs() <= MATCH_LEN
            && best.as_ref().is_none_or(|b| mean < b.0)
        {
            best = Some((mean, p95, kt, a));
        }
    }
    if let Some((mean, p95, kt, a)) = best {
        let needs_confirm = !kt.zone_confirmed && a.confidence < CONFIRM_BELOW;
        return Processed {
            analysis: a,
            track: TrackDecision::Existing {
                id: kt.id,
                mean_m: mean,
                p95_m: p95,
            },
            needs_confirm,
        };
    }
    if let Some(g) = detect_gate(&tr, &grid, &pf)
        && let Some(a) = analyze_with_gate(&tr, &grid, &g, &pf, None, None)
        && a.has_laps()
    {
        let needs_confirm = a.confidence < CONFIRM_BELOW;
        return Processed {
            analysis: a,
            track: TrackDecision::New,
            needs_confirm,
        };
    }
    Processed {
        analysis: no_laps(&tr),
        track: TrackDecision::None,
        needs_confirm: false,
    }
}

/// Recompute a ride against one specific track's gate (line moved, ride moved to a track).
pub fn process_with_track(points: &[Point], activity: ActivityType, kt: &KnownTrack) -> Processed {
    let pf = Profile::for_activity(activity);
    if points.len() < 2 {
        return process(points, activity, &[]);
    }
    let pr = Projection::new(LatLon {
        lat: points[0].lat,
        lon: points[0].lon,
    });
    let tr = Trace::new(points, pr);
    let grid = SegGrid::new(&tr, 20.0);
    let g = XyGate::from_gate(&kt.gate, &pr);
    match analyze_with_gate(
        &tr,
        &grid,
        &g,
        &pf,
        kt.entry.map(|e| pr.fwd(e)),
        kt.exit.map(|e| pr.fwd(e)),
    ) {
        Some(a) => {
            let needs_confirm = !kt.zone_confirmed && a.confidence < CONFIRM_BELOW;
            Processed {
                analysis: a,
                track: TrackDecision::Existing {
                    id: kt.id,
                    mean_m: 0.0,
                    p95_m: 0.0,
                },
                needs_confirm,
            }
        }
        None => Processed {
            analysis: no_laps(&tr),
            track: TrackDecision::None,
            needs_confirm: false,
        },
    }
}

/// Position of the trace at ride time `t` (for storing a confirmed entry/exit point).
pub fn position_at(points: &[Point], t: f64) -> Option<LatLon> {
    let i = points.partition_point(|p| p.t < t);
    points
        .get(i.min(points.len().saturating_sub(1)))
        .map(|p| LatLon {
            lat: p.lat,
            lon: p.lon,
        })
}
