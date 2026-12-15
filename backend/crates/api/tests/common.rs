#![allow(dead_code)]
use api::store::App;
use pipeline::geo::{Projection, Xy};
use pipeline::synth::{self, ORIGIN, Scenario};

pub const START: i64 = 1_765_000_000;

pub fn fit(sc: &Scenario, sigma: f64, serial: u32, start: i64) -> Vec<u8> {
    let s = synth::sample(&synth::truth(sc), 1.0, sigma, sc.seed);
    synth::write_fit(&s, start, 22, 0, serial)
}

pub fn fit_sport(sc: &Scenario, sport: u8, serial: u32, start: i64) -> Vec<u8> {
    let s = synth::sample(&synth::truth(sc), 1.0, 2.0, sc.seed);
    synth::write_fit(&s, start, sport, 0, serial)
}

pub fn csv(sc: &Scenario, start: i64) -> Vec<u8> {
    let s = synth::sample(&synth::truth(sc), 25.0, 0.5, sc.seed);
    synth::write_csv(&s, start)
}

/// A 5 km road run that never loops.
pub fn road_run_fit(start: i64) -> Vec<u8> {
    let pr = Projection::new(ORIGIN);
    let ctrl: Vec<Xy> = (0..40)
        .map(|i| Xy::new(i as f64 * 130.0, ((i * 7919) % 13) as f64 * 40.0))
        .collect();
    let mut s = vec![];
    let mut t = 0.0;
    for w in ctrl.windows(2) {
        let d = w[0].dist(w[1]);
        let mut x = 0.0;
        while x < d {
            s.push((t, pr.inv(w[0].add(w[1].sub(w[0]).scale(x / d))), 3.0));
            x += 3.0;
            t += 1.0;
        }
    }
    synth::write_fit(&s, start, 1, 0, 999)
}

pub async fn app() -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    let app = App::open(d.path()).await.unwrap();
    (d, app)
}
