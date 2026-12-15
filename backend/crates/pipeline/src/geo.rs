//! Local flat projection (metres) around a reference point. Good to well under 0.1 % over a few km.
use crate::model::LatLon;

const R: f64 = 6_371_008.8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

#[allow(clippy::should_implement_trait)]
impl Xy {
    pub fn new(x: f64, y: f64) -> Self {
        Xy { x, y }
    }
    pub fn sub(self, o: Xy) -> Xy {
        Xy::new(self.x - o.x, self.y - o.y)
    }
    pub fn add(self, o: Xy) -> Xy {
        Xy::new(self.x + o.x, self.y + o.y)
    }
    pub fn scale(self, k: f64) -> Xy {
        Xy::new(self.x * k, self.y * k)
    }
    pub fn dot(self, o: Xy) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: Xy) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dist(self, o: Xy) -> f64 {
        self.sub(o).len()
    }
    pub fn norm(self) -> Xy {
        let l = self.len();
        if l < 1e-12 {
            Xy::new(0.0, 0.0)
        } else {
            self.scale(1.0 / l)
        }
    }
    /// Rotate +90° (counter-clockwise).
    pub fn perp(self) -> Xy {
        Xy::new(-self.y, self.x)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    lat0: f64,
    lon0: f64,
    kx: f64,
    ky: f64,
}

impl Projection {
    pub fn new(origin: LatLon) -> Self {
        let ky = R.to_radians();
        let kx = ky * origin.lat.to_radians().cos();
        Projection {
            lat0: origin.lat,
            lon0: origin.lon,
            kx,
            ky,
        }
    }
    pub fn fwd(&self, p: LatLon) -> Xy {
        Xy::new((p.lon - self.lon0) * self.kx, (p.lat - self.lat0) * self.ky)
    }
    pub fn inv(&self, p: Xy) -> LatLon {
        LatLon {
            lat: self.lat0 + p.y / self.ky,
            lon: self.lon0 + p.x / self.kx,
        }
    }
}

/// Intersection of segments p1→p2 and q1→q2. Returns (fraction along p, fraction along q).
pub fn seg_intersect(p1: Xy, p2: Xy, q1: Xy, q2: Xy) -> Option<(f64, f64)> {
    let r = p2.sub(p1);
    let s = q2.sub(q1);
    let den = r.cross(s);
    if den.abs() < 1e-12 {
        return None;
    }
    let qp = q1.sub(p1);
    let t = qp.cross(s) / den;
    let u = qp.cross(r) / den;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some((t, u))
    } else {
        None
    }
}

/// Distance from point p to segment a→b.
pub fn dist_to_seg(p: Xy, a: Xy, b: Xy) -> f64 {
    let ab = b.sub(a);
    let l2 = ab.dot(ab);
    if l2 < 1e-12 {
        return p.dist(a);
    }
    let t = (p.sub(a).dot(ab) / l2).clamp(0.0, 1.0);
    p.dist(a.add(ab.scale(t)))
}

/// Haversine distance in metres.
pub fn haversine(a: LatLon, b: LatLon) -> f64 {
    let (la1, la2) = (a.lat.to_radians(), b.lat.to_radians());
    let dlat = la2 - la1;
    let dlon = (b.lon - a.lon).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * R * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_roundtrip_and_scale() {
        let o = LatLon {
            lat: 25.0,
            lon: 55.0,
        };
        let pr = Projection::new(o);
        let p = LatLon {
            lat: 25.001,
            lon: 55.001,
        };
        let xy = pr.fwd(p);
        let back = pr.inv(xy);
        assert!((back.lat - p.lat).abs() < 1e-12 && (back.lon - p.lon).abs() < 1e-12);
        let d = xy.len();
        let h = haversine(o, p);
        assert!((d - h).abs() / h < 1e-3, "{d} vs {h}");
    }
    #[test]
    fn intersect() {
        let r = seg_intersect(
            Xy::new(0., 0.),
            Xy::new(2., 0.),
            Xy::new(1., -1.),
            Xy::new(1., 1.),
        );
        let (t, u) = r.unwrap();
        assert!((t - 0.5).abs() < 1e-9 && (u - 0.5).abs() < 1e-9);
        assert!(
            seg_intersect(
                Xy::new(0., 0.),
                Xy::new(1., 0.),
                Xy::new(2., -1.),
                Xy::new(2., 1.)
            )
            .is_none()
        );
    }
}
