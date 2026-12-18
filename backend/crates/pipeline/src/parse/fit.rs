//! Garmin .fit activity files.
use super::{ParseError, clean};
use crate::model::{ActivityType, ParsedRide, Source};
use chrono::{DateTime, TimeZone, Utc};
use fitparser::profile::MesgNum;
use fitparser::{FitDataRecord, Value};

const SEMI: f64 = 180.0 / 2_147_483_648.0;

fn num(v: &Value) -> Option<f64> {
    Some(match v {
        Value::SInt8(x) => *x as f64,
        Value::UInt8(x) | Value::UInt8z(x) | Value::Byte(x) | Value::Enum(x) => *x as f64,
        Value::SInt16(x) => *x as f64,
        Value::UInt16(x) | Value::UInt16z(x) => *x as f64,
        Value::SInt32(x) => *x as f64,
        Value::UInt32(x) | Value::UInt32z(x) => *x as f64,
        Value::SInt64(x) => *x as f64,
        Value::UInt64(x) | Value::UInt64z(x) => *x as f64,
        Value::Float32(x) => *x as f64,
        Value::Float64(x) => *x,
        _ => return None,
    })
}

fn ts(v: &Value) -> Option<DateTime<Utc>> {
    match v {
        Value::Timestamp(t) => Some(t.with_timezone(&Utc)),
        _ => None,
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_lowercase()),
        other => num(other).map(|n| format!("#{n}")),
    }
}

fn field<'a>(r: &'a FitDataRecord, name: &str) -> Option<&'a Value> {
    r.fields()
        .iter()
        .find(|f| f.name() == name)
        .map(|f| f.value())
}

/// Map FIT sport / sub-sport / sport name to our activity type. Garmin's motocross profile shows up
/// as sport `motorcycling` (22) with a sub-sport this FIT profile may not name, or as a named sport.
pub fn activity_from(sport: Option<&str>, sub: Option<&str>, name: Option<&str>) -> ActivityType {
    let all = format!(
        "{} {} {}",
        sport.unwrap_or(""),
        sub.unwrap_or(""),
        name.unwrap_or("")
    );
    let all = all.to_lowercase();
    let has = |k: &str| all.contains(k);
    // A word ending in "mx" ("TrackMX", "MX II"): motocross watch apps often record as sport
    // "generic" and say MX only in the name.
    let mx_word = all
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w.ends_with("mx"));
    if has("motocross")
        || mx_word
        || has("motorcycling")
        || has("#22")
        || has("enduro")
        || has("atv")
    {
        ActivityType::Motocross
    } else if has("mountain") || has("mtb") || has("downhill") || has("bmx") {
        ActivityType::Mtb
    } else if has("cycling") || has("e_biking") || has("bike") || has("gravel") {
        ActivityType::Cycling
    } else if has("running") || has("track_run") || has("trail") {
        ActivityType::Running
    } else if has("walking") {
        ActivityType::Walking
    } else if has("hiking") {
        ActivityType::Hiking
    } else if has("driving") || has("auto_racing") || has("kart") {
        ActivityType::Driving
    } else {
        ActivityType::Other
    }
}

pub fn parse(bytes: &[u8]) -> Result<ParsedRide, ParseError> {
    let recs =
        fitparser::from_bytes(bytes).map_err(|e| ParseError::Corrupt("FIT", e.to_string()))?;
    let mut raw = Vec::new();
    let (mut sport, mut sub, mut name) = (None, None, None);
    let (mut serial, mut created) = (None, None);
    for r in &recs {
        match r.kind() {
            MesgNum::Record => {
                let (Some(t), Some(la), Some(lo)) = (
                    field(r, "timestamp").and_then(ts),
                    field(r, "position_lat").and_then(num),
                    field(r, "position_long").and_then(num),
                ) else {
                    continue;
                };
                let speed = field(r, "enhanced_speed")
                    .or_else(|| field(r, "speed"))
                    .and_then(num);
                let alt = field(r, "enhanced_altitude")
                    .or_else(|| field(r, "altitude"))
                    .and_then(num);
                let secs = t.timestamp_millis() as f64 / 1000.0;
                raw.push((secs, la * SEMI, lo * SEMI, speed, alt));
            }
            MesgNum::Session | MesgNum::Sport => {
                if sport.is_none() {
                    sport = field(r, "sport").and_then(text);
                }
                if sub.is_none() {
                    sub = field(r, "sub_sport").and_then(text);
                }
                if name.is_none() {
                    name = field(r, "name").and_then(text);
                }
            }
            MesgNum::FileId => {
                serial = field(r, "serial_number").and_then(num);
                created = field(r, "time_created").and_then(ts);
            }
            _ => {}
        }
    }
    let (t0, points) = clean(raw)?;
    let started_at = Utc
        .timestamp_millis_opt((t0 * 1000.0).round() as i64)
        .single()
        .ok_or(ParseError::Empty)?;
    let source_id = match (serial, created) {
        (Some(s), Some(c)) => Some(format!("fit:{}:{}", s as u64, c.timestamp())),
        (None, Some(c)) => Some(format!("fit::{}", c.timestamp())),
        _ => None,
    };
    Ok(ParsedRide {
        source: Source::FitUpload,
        source_id,
        started_at,
        activity: activity_from(sport.as_deref(), sub.as_deref(), name.as_deref()),
        points,
    })
}
