//! Synthetic rides for tests (no real GPS data in the public repo): a known loop, a parking-lot
//! start, joining/leaving mid-loop, optional pit break, GPS noise. Also a minimal FIT writer so
//! the real FIT parser is exercised end to end.
use crate::geo::{Projection, Xy};
use crate::model::LatLon;

/// Arbitrary origin that is not a real track.
pub const ORIGIN: LatLon = LatLon {
    lat: 12.3456,
    lon: 45.6789,
};

/// Tiny deterministic RNG (no dependency, reproducible tests).
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407))
    }
    pub fn uniform(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    pub fn gauss(&mut self) -> f64 {
        let (u1, u2) = (self.uniform().max(1e-12), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

/// A closed loop as a dense polyline (metres, ~0.5 m spacing) with cumulative arc length.
#[derive(Clone)]
pub struct Loop {
    pub pts: Vec<Xy>,
    pub cum: Vec<f64>,
}

impl Loop {
    /// Catmull-Rom through control points, closed.
    pub fn from_controls(ctrl: &[Xy]) -> Loop {
        let n = ctrl.len();
        let mut pts = Vec::new();
        for i in 0..n {
            let (p0, p1, p2, p3) = (
                ctrl[(i + n - 1) % n],
                ctrl[i],
                ctrl[(i + 1) % n],
                ctrl[(i + 2) % n],
            );
            let steps = (p1.dist(p2) / 0.5).ceil().max(1.0) as usize;
            for k in 0..steps {
                let t = k as f64 / steps as f64;
                let (t2, t3) = (t * t, t * t * t);
                let f = |a: f64, b: f64, c: f64, d: f64| {
                    0.5 * (2.0 * b
                        + (-a + c) * t
                        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                        + (-a + 3.0 * b - 3.0 * c + d) * t3)
                };
                pts.push(Xy::new(
                    f(p0.x, p1.x, p2.x, p3.x),
                    f(p0.y, p1.y, p2.y, p3.y),
                ));
            }
        }
        pts.push(pts[0]);
        let mut cum = vec![0.0];
        for w in pts.windows(2) {
            cum.push(cum.last().unwrap() + w[0].dist(w[1]));
        }
        Loop { pts, cum }
    }
    pub fn length(&self) -> f64 {
        *self.cum.last().unwrap()
    }
    /// Position at arc length s (wraps).
    pub fn at(&self, s: f64) -> Xy {
        let l = self.length();
        let s = s.rem_euclid(l);
        let i = self
            .cum
            .partition_point(|&c| c <= s)
            .clamp(1, self.pts.len() - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let seg = self.cum[i] - self.cum[i - 1];
        let f = if seg > 0.0 {
            (s - self.cum[i - 1]) / seg
        } else {
            0.0
        };
        a.add(b.sub(a).scale(f))
    }
}

/// An MX-like loop (~1.3 km) with a long start straight, hairpins and a section that runs
/// parallel to another 14 m apart (the kind of thing that fools naive line detection).
pub fn mx_loop() -> Loop {
    let c = [
        (0.0, 0.0),
        (180.0, 0.0),
        (240.0, 30.0),
        (230.0, 90.0),
        (150.0, 100.0),
        (60.0, 100.0),
        (40.0, 130.0),
        (80.0, 160.0),
        (200.0, 165.0),
        (260.0, 200.0),
        (220.0, 250.0),
        (60.0, 250.0),
        (-40.0, 200.0),
        (-60.0, 114.0),
        (-20.0, 86.0),
        (20.0, 86.0),
        (30.0, 50.0),
        (-40.0, 40.0),
        (-50.0, 10.0),
    ];
    Loop::from_controls(&c.map(|(x, y)| Xy::new(x, y)))
}

/// Same layout with one section moved by `shift` metres (a relaid season track).
pub fn mx_loop_moved(shift: f64) -> Loop {
    let c = [
        (0.0, 0.0),
        (180.0, 0.0),
        (240.0, 30.0),
        (230.0, 90.0),
        (150.0, 100.0),
        (60.0, 100.0),
        (40.0, 130.0),
        (80.0, 160.0),
        (200.0, 165.0),
        (260.0 + shift, 200.0 + shift),
        (220.0 + shift, 250.0 + shift),
        (60.0, 250.0 + shift),
        (-40.0, 200.0),
        (-60.0, 114.0),
        (-20.0, 86.0),
        (20.0, 86.0),
        (30.0, 50.0),
        (-40.0, 40.0),
        (-50.0, 10.0),
    ];
    Loop::from_controls(&c.map(|(x, y)| Xy::new(x, y)))
}

#[derive(Clone)]
pub struct Scenario {
    pub lp: Loop,
    /// Parking spot (metres).
    pub parking: Xy,
    /// Where the rider joins the loop (fraction of the lap) and where they leave it.
    pub join_frac: f64,
    pub leave_frac: f64,
    /// Laps per moto (complete loops between join and leave).
    pub motos: Vec<usize>,
    /// Seconds standing in the parking lot between motos, at start and at end.
    pub pit_s: f64,
    pub idle_start_s: f64,
    pub base_speed: f64,
    pub seed: u64,
    /// Stand still for `secs` at 60 % of complete lap number `lap` (1-based) of the first moto.
    pub lap_stop: Option<(usize, f64)>,
}

impl Scenario {
    pub fn mx(motos: Vec<usize>, seed: u64) -> Scenario {
        Scenario {
            lp: mx_loop(),
            parking: Xy::new(-150.0, -120.0),
            join_frac: 0.30,
            leave_frac: 0.25,
            motos,
            pit_s: 300.0,
            idle_start_s: 40.0,
            base_speed: 13.0,
            seed,
            lap_stop: None,
        }
    }
}

/// Dense truth trajectory (50 Hz): (t, xy, speed).
pub fn truth(sc: &Scenario) -> Vec<(f64, Xy, f64)> {
    let dt = 0.02;
    let mut rng = Rng::new(sc.seed);
    let mut out = Vec::new();
    let mut t = 0.0;
    let l = sc.lp.length();
    let stand = |out: &mut Vec<(f64, Xy, f64)>, t: &mut f64, p: Xy, secs: f64| {
        let end = *t + secs;
        while *t < end {
            out.push((*t, p, 0.0));
            *t += dt;
        }
    };
    let drive = |out: &mut Vec<(f64, Xy, f64)>, t: &mut f64, a: Xy, b: Xy, v: f64| {
        let d = a.dist(b);
        let mut s = 0.0;
        while s < d {
            out.push((*t, a.add(b.sub(a).scale(s / d)), v));
            s += v * dt;
            *t += dt;
        }
    };
    stand(&mut out, &mut t, sc.parking, sc.idle_start_s);
    for (mi, &laps) in sc.motos.iter().enumerate() {
        let join = sc.lp.at(sc.join_frac * l);
        drive(&mut out, &mut t, sc.parking, join, 6.0);
        // ride from join_frac through `laps` full loops to leave_frac of the following lap
        let start_s = sc.join_frac * l;
        let end_s = (laps as f64 + 1.0 + sc.leave_frac) * l;
        let mut s = start_s;
        let mut lap_k = -1i64;
        let mut lap_factor = 1.0;
        let mut stopped = false;
        while s < end_s {
            if let Some((lap, secs)) = sc.lap_stop
                && mi == 0
                && !stopped
                && s >= (lap as f64 + 0.6) * l
            {
                stopped = true;
                let p = sc.lp.at(s);
                let end = t + secs;
                while t < end {
                    out.push((t, p, 0.0));
                    t += dt;
                }
            }
            let k = (s / l).floor() as i64;
            if k != lap_k {
                lap_k = k;
                lap_factor = 0.94 + 0.12 * rng.uniform();
            }
            let ph = s / l * std::f64::consts::TAU;
            let v = sc.base_speed * lap_factor * (0.78 + 0.22 * (3.0 * ph).sin());
            out.push((t, sc.lp.at(s), v));
            s += v * dt;
            t += dt;
        }
        let leave = sc.lp.at(sc.leave_frac * l);
        drive(&mut out, &mut t, leave, sc.parking, 6.0);
        stand(
            &mut out,
            &mut t,
            sc.parking,
            if mi + 1 < sc.motos.len() {
                sc.pit_s
            } else {
                20.0
            },
        );
    }
    out
}

/// Sample the truth at `hz` with `sigma` metres of GPS noise (random walk-ish, like real GPS).
pub fn sample(truth: &[(f64, Xy, f64)], hz: f64, sigma: f64, seed: u64) -> Vec<(f64, LatLon, f64)> {
    let pr = Projection::new(ORIGIN);
    let mut rng = Rng::new(seed ^ 0x9e37);
    let step = 1.0 / hz;
    let mut out = Vec::new();
    let mut next = 0.0;
    let (mut ex, mut ey) = (0.0, 0.0);
    for &(t, p, v) in truth {
        if t + 1e-9 >= next {
            // correlated error: GPS error drifts rather than jumping
            ex = 0.9 * ex + 0.436 * sigma * rng.gauss();
            ey = 0.9 * ey + 0.436 * sigma * rng.gauss();
            let ll = pr.inv(Xy::new(p.x + ex, p.y + ey));
            out.push((t, ll, (v + 0.2 * rng.gauss()).max(0.0)));
            next += step;
        }
    }
    out
}

// ---------------------------------------------------------------- FIT writer (tests only)

const CRC: [u16; 16] = [
    0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800, 0xB401,
    0x5000, 0x9C01, 0x8801, 0x4400,
];
fn crc16(mut crc: u16, bytes: &[u8]) -> u16 {
    for &b in bytes {
        let mut tmp = CRC[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ CRC[(b & 0xF) as usize];
        tmp = CRC[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ CRC[((b >> 4) & 0xF) as usize];
    }
    crc
}

const FIT_EPOCH: i64 = 631_065_600;

/// Minimal valid FIT activity: file_id, 1 Hz records (lat, lon, speed), one session with sport.
/// `start_unix` is the absolute start; samples are rounded to whole seconds (FIT resolution).
pub fn write_fit(
    samples: &[(f64, LatLon, f64)],
    start_unix: i64,
    sport: u8,
    sub_sport: u8,
    serial: u32,
) -> Vec<u8> {
    let mut d: Vec<u8> = Vec::new();
    let def = |d: &mut Vec<u8>, local: u8, global: u16, fields: &[(u8, u8, u8)]| {
        d.push(0x40 | local);
        d.extend([0, 0]);
        d.extend(global.to_le_bytes());
        d.push(fields.len() as u8);
        for &(n, s, b) in fields {
            d.extend([n, s, b]);
        }
    };
    let ts = |unix: i64| ((unix - FIT_EPOCH) as u32).to_le_bytes();
    def(
        &mut d,
        0,
        0,
        &[
            (0, 1, 0x00),
            (1, 2, 0x84),
            (2, 2, 0x84),
            (3, 4, 0x8C),
            (4, 4, 0x86),
        ],
    );
    d.push(0);
    d.push(4); // type = activity
    d.extend(1u16.to_le_bytes()); // manufacturer garmin
    d.extend(1u16.to_le_bytes());
    d.extend(serial.to_le_bytes());
    d.extend(ts(start_unix));
    def(
        &mut d,
        1,
        20,
        &[(253, 4, 0x86), (0, 4, 0x85), (1, 4, 0x85), (6, 2, 0x84)],
    );
    let semi = |deg: f64| ((deg * 2_147_483_648.0 / 180.0).round() as i32).to_le_bytes();
    let mut last = i64::MIN;
    for &(t, ll, v) in samples {
        let unix = start_unix + t.round() as i64;
        if unix == last {
            continue;
        }
        last = unix;
        d.push(1);
        d.extend(ts(unix));
        d.extend(semi(ll.lat));
        d.extend(semi(ll.lon));
        d.extend(((v * 1000.0).round().clamp(0.0, 65534.0) as u16).to_le_bytes());
    }
    def(
        &mut d,
        2,
        18,
        &[(253, 4, 0x86), (2, 4, 0x86), (5, 1, 0x00), (6, 1, 0x00)],
    );
    d.push(2);
    d.extend(ts(last.max(start_unix)));
    d.extend(ts(start_unix));
    d.push(sport);
    d.push(sub_sport);
    let mut h = vec![14u8, 0x20];
    h.extend(2132u16.to_le_bytes());
    h.extend((d.len() as u32).to_le_bytes());
    h.extend(b".FIT");
    let hc = crc16(0, &h);
    h.extend(hc.to_le_bytes());
    h.extend(&d);
    let fc = crc16(0, &h);
    h.extend(fc.to_le_bytes());
    h
}

/// RaceBox-style CSV at the given samples.
pub fn write_csv(samples: &[(f64, LatLon, f64)], start_unix: i64) -> Vec<u8> {
    let mut s = String::from("Record,Time,Latitude,Longitude,Altitude,Speed (km/h)\n");
    for (i, &(t, ll, v)) in samples.iter().enumerate() {
        let ms = start_unix * 1000 + (t * 1000.0).round() as i64;
        let dt = chrono::DateTime::from_timestamp_millis(ms).unwrap();
        s.push_str(&format!(
            "{},{},{:.8},{:.8},10,{:.2}\n",
            i + 1,
            dt.format("%Y-%m-%dT%H:%M:%S%.3fZ"),
            ll.lat,
            ll.lon,
            v * 3.6
        ));
    }
    s.into_bytes()
}
