//! Core value types shared by parsers and the analysis.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// One GPS sample. `t` is seconds from the ride start.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub t: f64,
    pub lat: f64,
    pub lon: f64,
    /// m/s; filled from positions when the source has none.
    pub speed: f64,
    pub alt: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    FitUpload,
    RaceboxFile,
    GarminSync,
}

impl Source {
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::FitUpload => "fit_upload",
            Source::RaceboxFile => "racebox_file",
            Source::GarminSync => "garmin_sync",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityType {
    Motocross,
    Cycling,
    Mtb,
    Running,
    Walking,
    Hiking,
    Driving,
    Other,
}

impl ActivityType {
    pub const ALL: [ActivityType; 8] = [
        ActivityType::Motocross,
        ActivityType::Cycling,
        ActivityType::Mtb,
        ActivityType::Running,
        ActivityType::Walking,
        ActivityType::Hiking,
        ActivityType::Driving,
        ActivityType::Other,
    ];
    pub fn as_str(&self) -> &'static str {
        match self {
            ActivityType::Motocross => "motocross",
            ActivityType::Cycling => "cycling",
            ActivityType::Mtb => "mtb",
            ActivityType::Running => "running",
            ActivityType::Walking => "walking",
            ActivityType::Hiking => "hiking",
            ActivityType::Driving => "driving",
            ActivityType::Other => "other",
        }
    }
    /// The track type proposed for a new track found in a ride of this activity.
    pub fn default_track_type(&self) -> TrackType {
        match self {
            ActivityType::Motocross => TrackType::Motocross,
            ActivityType::Running | ActivityType::Walking => TrackType::RunningTrack,
            ActivityType::Mtb => TrackType::PumpTrack,
            ActivityType::Driving => TrackType::Circuit,
            _ => TrackType::Other,
        }
    }
}

impl fmt::Display for ActivityType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ActivityType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ActivityType::ALL
            .into_iter()
            .find(|a| a.as_str() == s)
            .ok_or_else(|| format!("unknown activity type '{s}'"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackType {
    Circuit,
    Motocross,
    Supercross,
    EnduroDesert,
    RunningTrack,
    PumpTrack,
    Other,
}

impl TrackType {
    pub const ALL: [TrackType; 7] = [
        TrackType::Circuit,
        TrackType::Motocross,
        TrackType::Supercross,
        TrackType::EnduroDesert,
        TrackType::RunningTrack,
        TrackType::PumpTrack,
        TrackType::Other,
    ];
    pub fn as_str(&self) -> &'static str {
        match self {
            TrackType::Circuit => "circuit",
            TrackType::Motocross => "motocross",
            TrackType::Supercross => "supercross",
            TrackType::EnduroDesert => "enduro_desert",
            TrackType::RunningTrack => "running_track",
            TrackType::PumpTrack => "pump_track",
            TrackType::Other => "other",
        }
    }
}

impl FromStr for TrackType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        TrackType::ALL
            .into_iter()
            .find(|a| a.as_str() == s)
            .ok_or_else(|| format!("unknown track type '{s}'"))
    }
}

/// A ride as it comes out of a parser: absolute start time, the sport and cleaned points.
#[derive(Debug, Clone)]
pub struct ParsedRide {
    pub source: Source,
    /// Stable id from the source (e.g. FIT serial + creation time) for dedupe beyond the file hash.
    pub source_id: Option<String>,
    pub started_at: DateTime<Utc>,
    pub activity: ActivityType,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// The start/finish gate: a segment from `a` to `b`. Riding direction is to the LEFT of a→b
/// (i.e. the normal is a→b rotated +90°), so a rider crossing in the right direction sees `a` on
/// their right.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub a: LatLon,
    pub b: LatLon,
}
