//! RaceBox Mini S CSV exports. The exact column set varies by app version, so columns are found by
//! name (case-insensitive) and the header row may follow some metadata lines.
//! GAP: verify against a real Mini S export once a golden RaceBox file exists (tt-4p4.1).
use super::{ParseError, clean};
use crate::model::{ActivityType, ParsedRide, Source};
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};

#[derive(Default, Debug)]
struct Cols {
    time: Option<usize>,
    date: Option<usize>,
    lat: Option<usize>,
    lon: Option<usize>,
    speed: Option<(usize, f64)>,
    alt: Option<usize>,
}

fn norm(h: &str) -> String {
    h.trim().trim_matches('"').to_lowercase()
}

fn find_cols(header: &[String]) -> Cols {
    let mut c = Cols::default();
    for (i, h) in header.iter().enumerate() {
        let base = h.split(['(', '[']).next().unwrap_or("").trim();
        match base {
            "lat" | "latitude" => c.lat = c.lat.or(Some(i)),
            "lon" | "lng" | "long" | "longitude" => c.lon = c.lon.or(Some(i)),
            "time" | "timestamp" | "utc" | "datetime" | "date time" | "gps time" | "utc time" => {
                c.time = c.time.or(Some(i))
            }
            "date" => c.date = c.date.or(Some(i)),
            "alt" | "altitude" | "elevation" | "height" => c.alt = c.alt.or(Some(i)),
            _ if base.contains("speed") && c.speed.is_none() => {
                // Unit from the header; RaceBox shows km/h, so that is the default.
                let k = if h.contains("m/s") || h.contains("mps") {
                    1.0
                } else if h.contains("mph") {
                    0.44704
                } else if h.contains("knot") || h.contains("kn)") {
                    0.514444
                } else {
                    1.0 / 3.6
                };
                c.speed = Some((i, k));
            }
            _ => {}
        }
    }
    c
}

/// Parsed time cell: absolute, or a time of day / relative seconds that needs a date.
enum Tm {
    Abs(f64),
    TimeOfDay(NaiveTime),
    Rel(f64),
}

fn parse_time(s: &str) -> Option<Tm> {
    let s = s.trim().trim_matches('"');
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(Tm::Abs(dt.timestamp_millis() as f64 / 1000.0));
    }
    for f in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y/%m/%d %H:%M:%S%.f",
        "%d.%m.%Y %H:%M:%S%.f",
        "%d/%m/%Y %H:%M:%S%.f",
    ] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s.trim_end_matches('Z'), f) {
            return Some(Tm::Abs(n.and_utc().timestamp_millis() as f64 / 1000.0));
        }
    }
    for f in ["%H:%M:%S%.f", "%H:%M:%S"] {
        if let Ok(t) = NaiveTime::parse_from_str(s, f) {
            return Some(Tm::TimeOfDay(t));
        }
    }
    let v: f64 = s.parse().ok()?;
    Some(if v > 1e12 {
        Tm::Abs(v / 1000.0)
    } else if v > 1e9 {
        Tm::Abs(v)
    } else {
        Tm::Rel(v)
    })
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim().trim_matches('"');
    ["%Y-%m-%d", "%d.%m.%Y", "%d/%m/%Y", "%Y/%m/%d"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(s, f).ok())
}

fn num(s: &str) -> Option<f64> {
    s.trim().trim_matches('"').replace(',', ".").parse().ok()
}

pub fn parse(bytes: &[u8], fallback_start: DateTime<Utc>) -> Result<ParsedRide, ParseError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ParseError::Corrupt("CSV", "not UTF-8 text".into()))?;
    let lines: Vec<&str> = text.lines().collect();
    // Header = first line with both a latitude and a longitude column.
    let (hidx, delim) = lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            let d = if l.matches(';').count() > l.matches(',').count() {
                ';'
            } else {
                ','
            };
            let hs: Vec<String> = l.split(d).map(norm).collect();
            let c = find_cols(&hs);
            (c.lat.is_some() && c.lon.is_some()).then_some((i, d))
        })
        .ok_or_else(|| {
            ParseError::Corrupt("RaceBox CSV", "no latitude/longitude columns found".into())
        })?;
    let header: Vec<String> = lines[hidx].split(delim).map(norm).collect();
    let c = find_cols(&header);
    let (lat_i, lon_i) = (c.lat.unwrap(), c.lon.unwrap());
    let fallback_date = fallback_start.date_naive();
    let mut raw = Vec::new();
    let mut idx = 0f64;
    for l in &lines[hidx + 1..] {
        if l.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = l.split(delim).collect();
        let (Some(la), Some(lo)) = (
            f.get(lat_i).and_then(|s| num(s)),
            f.get(lon_i).and_then(|s| num(s)),
        ) else {
            continue;
        };
        let date = c
            .date
            .and_then(|i| f.get(i))
            .and_then(|s| parse_date(s))
            .unwrap_or(fallback_date);
        let t = match c.time.and_then(|i| f.get(i)).and_then(|s| parse_time(s)) {
            Some(Tm::Abs(t)) => t,
            Some(Tm::TimeOfDay(tod)) => {
                date.and_time(tod).and_utc().timestamp_millis() as f64 / 1000.0
            }
            Some(Tm::Rel(r)) => fallback_start.timestamp() as f64 + r,
            None if c.time.is_none() => {
                // No time column at all: assume RaceBox's 25 Hz.
                idx += 1.0;
                fallback_start.timestamp() as f64 + idx / 25.0
            }
            None => continue,
        };
        let speed = c
            .speed
            .and_then(|(i, k)| f.get(i).and_then(|s| num(s)).map(|v| v * k));
        let alt = c.alt.and_then(|i| f.get(i)).and_then(|s| num(s));
        raw.push((t, la, lo, speed, alt));
    }
    let (t0, points) = clean(raw)?;
    let started_at = Utc
        .timestamp_millis_opt((t0 * 1000.0).round() as i64)
        .single()
        .ok_or(ParseError::Empty)?;
    Ok(ParsedRide {
        source: Source::RaceboxFile,
        source_id: None,
        started_at,
        // RaceBox is used on the kids' MX bikes; editable per ride.
        activity: ActivityType::Motocross,
        points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fb() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 13, 0, 0, 0).unwrap()
    }
    #[test]
    fn iso_times_kmh_with_metadata_lines() {
        let csv = "RaceBox export\nDevice,Mini S\n\nRecord,Time,Latitude,Longitude,Altitude,Speed (km/h)\n\
                   1,2026-12-13T08:00:00.000Z,10.0,20.0,5,36\n2,2026-12-13T08:00:00.040Z,10.0000036,20.0,5,36\n";
        let r = parse(csv.as_bytes(), fb()).unwrap();
        assert_eq!(r.points.len(), 2);
        assert!((r.points[0].speed - 10.0).abs() < 1e-9);
        assert!((r.points[1].t - 0.04).abs() < 1e-6);
        assert_eq!(
            r.started_at,
            Utc.with_ymd_and_hms(2026, 12, 13, 8, 0, 0).unwrap()
        );
    }
    #[test]
    fn semicolon_time_of_day_and_date_column() {
        let csv = "Date;Time;Lat;Lon;Speed (m/s)\n13.12.2026;08:00:01.0;10,0;20,0;3\n13.12.2026;08:00:02.0;10,0001;20,0;3\n";
        let r = parse(csv.as_bytes(), fb()).unwrap();
        assert_eq!(r.points.len(), 2);
        assert_eq!(
            r.started_at,
            Utc.with_ymd_and_hms(2026, 12, 13, 8, 0, 1).unwrap()
        );
        assert!((r.points[1].speed - 3.0).abs() < 1e-9);
    }
    #[test]
    fn missing_columns_is_corrupt_and_no_rows_is_empty() {
        assert!(matches!(
            parse(b"a,b\n1,2\n", fb()),
            Err(ParseError::Corrupt(..))
        ));
        assert_eq!(
            parse(b"time,lat,lon\n", fb()).unwrap_err(),
            ParseError::Empty
        );
    }
}
