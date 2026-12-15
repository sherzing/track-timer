//! Parsers: raw file bytes → [`ParsedRide`]. Pure functions, never touch the input bytes.
pub mod fit;
pub mod racebox;

use crate::geo::{Projection, Xy};
use crate::model::{LatLon, ParsedRide, Point};
use chrono::{DateTime, Utc};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum ParseError {
    #[error("the file is empty or has no GPS positions")]
    Empty,
    #[error("the file is damaged or not a valid {0} file: {1}")]
    Corrupt(&'static str, String),
    #[error("unsupported file type: {0}")]
    Unsupported(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Fit,
    RaceboxCsv,
}

/// Sniff the format from content (not the file name).
pub fn detect(bytes: &[u8]) -> Result<Format, ParseError> {
    if bytes.is_empty() {
        return Err(ParseError::Empty);
    }
    if bytes.len() >= 12 && &bytes[8..12] == b".FIT" {
        return Ok(Format::Fit);
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
    if head.contains("lat") && (head.contains(',') || head.contains(';')) {
        return Ok(Format::RaceboxCsv);
    }
    if head.contains("<gpx") || head.contains("[header]") {
        return Err(ParseError::Unsupported(
            "GPX/VBO import is not supported yet; export CSV from RaceBox".into(),
        ));
    }
    Err(ParseError::Unsupported(
        "not a .fit or RaceBox .csv file".into(),
    ))
}

/// Parse any supported file. `fallback_start` is used when the file has times but no date.
pub fn parse_any(bytes: &[u8], fallback_start: DateTime<Utc>) -> Result<ParsedRide, ParseError> {
    match detect(bytes)? {
        Format::Fit => fit::parse(bytes),
        Format::RaceboxCsv => racebox::parse(bytes, fallback_start),
    }
}

/// (absolute seconds, lat, lon, speed m/s, altitude m) as read from a file.
pub(crate) type RawSample = (f64, f64, f64, Option<f64>, Option<f64>);

/// Speeds above this are GPS spikes for any activity we support (~290 km/h).
const MAX_SPEED: f64 = 80.0;

/// Sort, drop duplicates and spikes, fill missing speeds from positions. `raw` holds absolute
/// times in seconds; output times are relative to the first kept point.
pub(crate) fn clean(mut raw: Vec<RawSample>) -> Result<(f64, Vec<Point>), ParseError> {
    raw.retain(|r| {
        r.1.is_finite()
            && r.2.is_finite()
            && r.1.abs() <= 90.0
            && r.2.abs() <= 180.0
            && !(r.1 == 0.0 && r.2 == 0.0)
    });
    raw.sort_by(|a, b| a.0.total_cmp(&b.0));
    raw.dedup_by(|b, a| (b.0 - a.0).abs() < 1e-6);
    if raw.len() < 2 {
        return Err(ParseError::Empty);
    }
    let pr = Projection::new(LatLon {
        lat: raw[0].1,
        lon: raw[0].2,
    });
    let mut kept: Vec<(RawSample, Xy)> = Vec::with_capacity(raw.len());
    for r in raw {
        let xy = pr.fwd(LatLon { lat: r.1, lon: r.2 });
        if let Some(prev) = kept.last() {
            let dt = r.0 - prev.0.0;
            if dt > 0.0 && xy.dist(prev.1) / dt > MAX_SPEED {
                continue; // spike
            }
        }
        kept.push((r, xy));
    }
    if kept.len() < 2 {
        return Err(ParseError::Empty);
    }
    let t0 = kept[0].0.0;
    let n = kept.len();
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let (r, _) = kept[i];
        let speed = match r.3 {
            Some(s) if s.is_finite() && s >= 0.0 => s,
            _ => {
                // central difference over neighbours
                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                let dt = kept[b].0.0 - kept[a].0.0;
                if dt > 0.0 {
                    kept[b].1.dist(kept[a].1) / dt
                } else {
                    0.0
                }
            }
        };
        pts.push(Point {
            t: r.0 - t0,
            lat: r.1,
            lon: r.2,
            speed,
            alt: r.4,
        });
    }
    Ok((t0, pts))
}
