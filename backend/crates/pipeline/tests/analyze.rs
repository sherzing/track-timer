//! Spec 01 checks 1–3, 9, 10 (pipeline part) on synthetic rides with known truth.
use pipeline::analyze::{self, KnownTrack, LapKind, Reason, TrackDecision};
use pipeline::geo::{Projection, Xy, seg_intersect};
use pipeline::model::{ActivityType, Gate, Point};
use pipeline::parse;
use pipeline::synth::{self, Loop, ORIGIN, Scenario};

const START: i64 = 1_765_000_000;

fn ride_fit(sc: &Scenario, sigma: f64) -> (Vec<Point>, Vec<(f64, Xy, f64)>) {
    let tr = synth::truth(sc);
    let s = synth::sample(&tr, 1.0, sigma, sc.seed);
    let bytes = synth::write_fit(&s, START, 22, 0, sc.seed as u32);
    let r = parse::parse_any(&bytes, chrono::DateTime::from_timestamp(0, 0).unwrap()).unwrap();
    (r.points, tr)
}

fn ride_csv(sc: &Scenario, sigma: f64) -> (Vec<Point>, Vec<(f64, Xy, f64)>) {
    let tr = synth::truth(sc);
    let s = synth::sample(&tr, 25.0, sigma, sc.seed);
    let r = parse::parse_any(
        &synth::write_csv(&s, START),
        chrono::DateTime::from_timestamp(0, 0).unwrap(),
    )
    .unwrap();
    (r.points, tr)
}

/// Truth crossing times of a gate (directional), debounced 20 s. Times relative to the first
/// sample (parsers rebase to the first kept point, which is truth t=0).
fn truth_crossings(tr: &[(f64, Xy, f64)], g: &Gate) -> Vec<f64> {
    let pr = Projection::new(ORIGIN);
    let (a, b) = (pr.fwd(g.a), pr.fwd(g.b));
    let n = b.sub(a).perp().norm();
    let mut out: Vec<f64> = vec![];
    for w in tr.windows(2) {
        let (p1, p2) = (w[0].1, w[1].1);
        if p2.sub(p1).dot(n) <= 0.0 {
            continue;
        }
        if let Some((f, _)) = seg_intersect(p1, p2, a, b) {
            let t = w[0].0 + f * (w[1].0 - w[0].0);
            if out.last().is_none_or(|&l| t - l > 20.0) {
                out.push(t);
            }
        }
    }
    out
}

fn check_lap_times(
    points_tr: (Vec<Point>, Vec<(f64, Xy, f64)>),
    laps_expected: usize,
    tol: f64,
) -> analyze::Processed {
    let (pts, tr) = points_tr;
    let pr = analyze::process(&pts, ActivityType::Motocross, &[]);
    assert_eq!(pr.track, TrackDecision::New);
    let a = &pr.analysis;
    let complete: Vec<_> = a.complete_laps().collect();
    assert_eq!(complete.len(), laps_expected, "laps: {:#?}", a.laps);
    let truth = truth_crossings(&tr, a.gate.as_ref().unwrap());
    let ref_laps: Vec<f64> = truth.windows(2).map(|w| w[1] - w[0]).collect();
    let mut worst: f64 = 0.0;
    for l in &complete {
        // match by start time
        let k = truth
            .iter()
            .position(|&t| (t - l.start_s).abs() < 3.0)
            .expect("lap start matches a truth crossing");
        let err = (l.duration_s - ref_laps[k]).abs();
        worst = worst.max(err);
    }
    assert!(worst <= tol, "worst lap error {worst:.3}s > {tol}");
    pr
}

#[test]
fn check1_2_garmin_1hz_parking_lot_start_join_mid_loop() {
    for seed in 1..=5 {
        let sc = Scenario::mx(vec![8], seed);
        let pr = check_lap_times(ride_fit(&sc, 2.5), 8, 1.0);
        let a = &pr.analysis;
        // out-lap and in-lap flagged, not counted
        assert_eq!(a.laps.first().unwrap().kind, LapKind::Out);
        assert_eq!(a.laps.last().unwrap().kind, LapKind::In);
        assert!(a.best_lap().is_some() && a.theoretical_best_s.is_some());
        assert!(a.theoretical_best_s.unwrap() <= a.best_lap().unwrap().duration_s + 1e-9);
        // zone starts after the parking lot (40 s standing + ~200 m approach) and ends before the drive back
        let z = a.zone.unwrap();
        assert!(z.entry_s > 40.0 + 20.0, "entry {}", z.entry_s);
        assert!(
            z.exit_s < a.duration_s - 20.0 - 20.0,
            "exit {} of {}",
            z.exit_s,
            a.duration_s
        );
        assert!(
            a.confidence >= analyze::CONFIRM_BELOW,
            "confidence {}",
            a.confidence
        );
        assert!(!pr.needs_confirm);
    }
}

#[test]
fn check2_racebox_25hz_within_0_2s() {
    for seed in 11..=13 {
        // 0.5 m correlated noise models a 25 Hz RaceBox; to be checked on real files (golden set)
        check_lap_times(ride_csv(&Scenario::mx(vec![6], seed), 0.5), 6, 0.2);
    }
}

#[test]
fn check9_no_off_track_time_in_complete_laps() {
    let sc = Scenario::mx(vec![5], 21);
    let (pts, tr) = ride_fit(&sc, 2.5);
    let a = analyze::process(&pts, ActivityType::Motocross, &[]).analysis;
    let l = sc.lp.length();
    // truth: time when the rider first reaches the loop and when they leave it
    let pr = Projection::new(ORIGIN);
    let join = sc.lp.at(sc.join_frac * l);
    let t_join = tr.iter().find(|x| x.1.dist(join) < 1.0).unwrap().0;
    for lap in a.complete_laps() {
        assert!(
            lap.start_s > t_join,
            "complete lap starts before joining the track"
        );
    }
    let _ = pr;
}

#[test]
fn motos_split_on_pit_break_and_pit_stop_lap_is_partial() {
    let mut sc = Scenario::mx(vec![4, 3], 31);
    sc.lap_stop = Some((2, 35.0));
    let (pts, _) = ride_fit(&sc, 2.0);
    let a = analyze::process(&pts, ActivityType::Motocross, &[]).analysis;
    assert_eq!(a.motos.len(), 2, "motos {:?}", a.motos);
    let pit: Vec<_> = a
        .laps
        .iter()
        .filter(|l| l.reason == Some(Reason::PitStop))
        .collect();
    assert_eq!(pit.len(), 1, "{:#?}", a.laps);
    assert_eq!(a.complete_laps().count(), 4 + 3 - 1);
    assert!(a.laps.iter().filter(|l| l.kind == LapKind::Out).count() == 2);
}

fn known(id: i64, a: &analyze::Analysis, confirmed: bool) -> KnownTrack {
    KnownTrack {
        id,
        gate: a.gate.unwrap(),
        shape: a.shape.clone(),
        length_m: a.length_m,
        entry: None,
        exit: None,
        zone_confirmed: confirmed,
    }
}

#[test]
fn check3_and_10_second_ride_reuses_stored_gate_and_moved_layout_is_new_track() {
    let first = analyze::process(
        &ride_fit(&Scenario::mx(vec![6], 41), 2.5).0,
        ActivityType::Motocross,
        &[],
    )
    .analysis;
    let kt = known(7, &first, false);
    // same layout, other day, other noise, RaceBox
    let second = analyze::process(
        &ride_csv(&Scenario::mx(vec![5], 42), 1.0).0,
        ActivityType::Motocross,
        std::slice::from_ref(&kt),
    );
    match second.track {
        TrackDecision::Existing { id, .. } => assert_eq!(id, 7),
        other => panic!("expected match, got {other:?}"),
    }
    assert_eq!(
        second.analysis.gate,
        Some(kt.gate),
        "stored gate must be reused unchanged"
    );
    assert_eq!(second.analysis.complete_laps().count(), 5);
    // relaid layout: one section moved 25 m
    let mut moved = Scenario::mx(vec![5], 43);
    moved.lp = synth::mx_loop_moved(25.0);
    let third = analyze::process(
        &ride_fit(&moved, 2.5).0,
        ActivityType::Motocross,
        std::slice::from_ref(&kt),
    );
    assert_eq!(third.track, TrackDecision::New);
}

#[test]
fn check9_confirmed_track_needs_no_confirm() {
    let first = analyze::process(
        &ride_fit(&Scenario::mx(vec![2], 51), 2.5).0,
        ActivityType::Motocross,
        &[],
    );
    let kt = known(1, &first.analysis, true);
    // a messy ride: only 2 laps → lower confidence, but the track is confirmed
    let again = analyze::process(
        &ride_fit(&Scenario::mx(vec![2], 52), 4.0).0,
        ActivityType::Motocross,
        &[kt],
    );
    assert!(matches!(again.track, TrackDecision::Existing { .. }));
    assert!(!again.needs_confirm);
}

#[test]
fn check12_road_run_has_no_laps() {
    // 5 km meandering out-and-away route, never repeats
    let ctrl: Vec<Xy> = (0..40)
        .map(|i| Xy::new(i as f64 * 130.0, ((i * 7919) % 13) as f64 * 40.0))
        .collect();
    let pr = Projection::new(ORIGIN);
    let mut pts = vec![];
    let mut t = 0.0;
    for w in ctrl.windows(2) {
        let d = w[0].dist(w[1]);
        let mut s = 0.0;
        while s < d {
            let p = w[0].add(w[1].sub(w[0]).scale(s / d));
            let ll = pr.inv(p);
            pts.push(Point {
                t,
                lat: ll.lat,
                lon: ll.lon,
                speed: 3.0,
                alt: None,
            });
            s += 3.0;
            t += 1.0;
        }
    }
    let r = analyze::process(&pts, ActivityType::Running, &[]);
    assert_eq!(r.track, TrackDecision::None);
    assert!(!r.analysis.has_laps());
    assert!(r.analysis.distance_m > 4000.0);
}

#[test]
fn running_track_gets_laps() {
    let oval = Loop::from_controls(&[
        Xy::new(0., 0.),
        Xy::new(85., 0.),
        Xy::new(120., 36.),
        Xy::new(85., 73.),
        Xy::new(0., 73.),
        Xy::new(-35., 36.),
    ]);
    let mut sc = Scenario::mx(vec![6], 61);
    sc.lp = oval;
    sc.base_speed = 4.0;
    let (pts, _) = ride_fit(&sc, 2.0);
    let r = analyze::process(&pts, ActivityType::Running, &[]);
    assert_eq!(r.track, TrackDecision::New);
    assert_eq!(r.analysis.complete_laps().count(), 6);
}

#[test]
fn deterministic() {
    let (pts, _) = ride_fit(&Scenario::mx(vec![4], 71), 2.5);
    let a = analyze::process(&pts, ActivityType::Motocross, &[]).analysis;
    let b = analyze::process(&pts, ActivityType::Motocross, &[]).analysis;
    assert_eq!(a, b);
}
