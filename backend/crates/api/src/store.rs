//! Domain operations on SQLite + the raw store. HTTP handlers and the CLI both call these.
//! Every write that touches more than one row runs in one transaction.
use crate::rawstore::{RawStore, crash_point, sha256_hex};
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, SecondsFormat, Utc};
use pipeline::analyze::{self, Analysis, KnownTrack, TrackDecision};
use pipeline::geo::haversine;
use pipeline::model::{ActivityType, Gate, LatLon, Point, Source, TrackType};
use pipeline::parse::{self, ParseError};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqliteConnection, SqlitePool};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

pub const VENUE_RADIUS_M: f64 = 1500.0;
pub const MAP_POINTS: usize = 3000;

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[derive(Clone)]
pub struct App {
    pub pool: SqlitePool,
    pub raw: RawStore,
    pub data_dir: PathBuf,
}

// ------------------------------------------------------------------ API types (see api.md)

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rider {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub bike: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RiderChip {
    pub id: i64,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TrackRef {
    pub id: i64,
    pub label: String,
    #[serde(rename = "type")]
    pub track_type: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Track {
    pub id: i64,
    pub venue_id: i64,
    pub venue_name: String,
    pub label: String,
    #[serde(rename = "type")]
    pub track_type: String,
    pub kind: String,
    pub length_m: f64,
    pub gate: Gate,
    pub zone_confirmed: bool,
    pub ride_count: i64,
    pub first_ride: Option<String>,
    pub last_ride: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RideSummary {
    pub id: i64,
    pub started_at: String,
    pub source: String,
    pub activity_type: String,
    pub duration_s: f64,
    pub distance_m: f64,
    pub track: Option<TrackRef>,
    pub status: String,
    pub lap_count: i64,
    pub best_lap_s: Option<f64>,
    pub riders: Vec<RiderChip>,
    pub default_rider: Option<RiderChip>,
    pub needs_confirm: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LapOut {
    pub idx: i64,
    pub moto: i64,
    pub start_s: f64,
    pub end_s: f64,
    pub duration_s: f64,
    pub kind: String,
    pub reason: Option<String>,
    pub rider: Option<RiderChip>,
    pub delta_to_best_s: Option<f64>,
    pub sectors_s: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ZoneOut {
    pub entry_s: f64,
    pub exit_s: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RideDetail {
    #[serde(flatten)]
    pub summary: RideSummary,
    pub laps: Vec<LapOut>,
    pub motos: Vec<analyze::Moto>,
    pub best_lap: Option<LapOut>,
    pub theoretical_best_s: Option<f64>,
    pub confidence: f64,
    pub zone: Option<ZoneOut>,
    pub gate: Option<Gate>,
    /// [t, lat, lon, speed]
    pub points: Vec<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UploadResult {
    pub filename: String,
    pub status: &'static str,
    pub ride_id: Option<i64>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub watch_wearer: Option<RiderChip>,
    pub owner: Option<RiderChip>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryRide {
    pub ride_id: i64,
    pub started_at: String,
    pub best_s: f64,
    pub complete_laps: i64,
    pub stddev_s: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryTrack {
    pub track: Track,
    pub pb_s: Option<f64>,
    pub pb_ride_id: Option<i64>,
    pub rides: Vec<HistoryRide>,
}

#[derive(Debug, Clone, Serialize)]
pub struct History {
    pub rider: Rider,
    pub tracks: Vec<HistoryTrack>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Integrity {
    pub ok: bool,
    pub checked_at: Option<String>,
    pub message: Option<String>,
}

/// Errors the HTTP layer turns into 4xx.
#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Invalid(String),
}

fn invalid(msg: impl Into<String>) -> anyhow::Error {
    UserError::Invalid(msg.into()).into()
}

// ------------------------------------------------------------------ open, migrate, backup

impl App {
    pub async fn open(data_dir: &Path) -> Result<App> {
        std::fs::create_dir_all(data_dir.join("backups"))?;
        let db_path = data_dir.join("track-timer.db");
        let opts = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await?;
        let migrator = sqlx::migrate!("./migrations");
        // Back up before any schema change (spec: data safety).
        let applied: i64 =
            match sqlx::query("SELECT COUNT(*) FROM _sqlx_migrations WHERE success = 1")
                .fetch_one(&pool)
                .await
            {
                Ok(r) => r.get(0),
                Err(_) => 0,
            };
        let pending = migrator.iter().count() as i64 - applied;
        if applied > 0 && pending > 0 {
            let dest = data_dir.join("backups").join(format!(
                "pre-migrate-{}.db",
                Utc::now().format("%Y%m%dT%H%M%S")
            ));
            sqlx::query("VACUUM INTO ?")
                .bind(dest.to_string_lossy().to_string())
                .execute(&pool)
                .await
                .context("backup before migration")?;
        }
        crash_point("before_migrate");
        migrator.run(&pool).await?;
        let raw = RawStore::open(data_dir.join("raw"))?;
        Ok(App {
            pool,
            raw,
            data_dir: data_dir.to_path_buf(),
        })
    }

    /// Consistent copy of the database (safe while running).
    pub async fn backup_db(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            bail!(
                "backup target {} exists; refusing to overwrite",
                dest.display()
            );
        }
        sqlx::query("VACUUM INTO ?")
            .bind(dest.to_string_lossy().to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

// ------------------------------------------------------------------ settings & riders

async fn setting(c: &mut SqliteConnection, key: &str) -> Result<Option<String>> {
    Ok(sqlx::query("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&mut *c)
        .await?
        .and_then(|r| r.get(0)))
}

async fn set_setting(c: &mut SqliteConnection, key: &str, v: Option<String>) -> Result<()> {
    sqlx::query("INSERT INTO settings(key, value) VALUES(?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(v)
        .execute(&mut *c)
        .await?;
    Ok(())
}

async fn chip(c: &mut SqliteConnection, id: Option<i64>) -> Result<Option<RiderChip>> {
    let Some(id) = id else { return Ok(None) };
    Ok(
        sqlx::query("SELECT id, name, color FROM riders WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *c)
            .await?
            .map(|r| RiderChip {
                id: r.get(0),
                name: r.get(1),
                color: r.get(2),
            }),
    )
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

impl App {
    pub async fn riders(&self) -> Result<Vec<Rider>> {
        Ok(
            sqlx::query("SELECT id, name, color, bike FROM riders ORDER BY id")
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|r| Rider {
                    id: r.get(0),
                    name: r.get(1),
                    color: r.get(2),
                    bike: r.get(3),
                })
                .collect(),
        )
    }

    pub async fn rider(&self, id: i64) -> Result<Rider> {
        self.riders()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| UserError::NotFound("rider").into())
    }

    pub async fn create_rider(
        &self,
        name: &str,
        color: &str,
        bike: Option<String>,
    ) -> Result<Rider> {
        let name = name.trim();
        if name.is_empty() || !valid_color(color) {
            return Err(invalid("a rider needs a name and a colour like #E4572E"));
        }
        let mut tx = self.pool.begin().await?;
        let id: i64 = sqlx::query(
            "INSERT INTO riders(name, color, bike, created_at) VALUES(?,?,?,?) RETURNING id",
        )
        .bind(name)
        .bind(color)
        .bind(bike)
        .bind(now())
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        if setting(&mut tx, "owner_id").await?.is_none() {
            set_setting(&mut tx, "owner_id", Some(id.to_string())).await?;
            // Watch rides imported before any rider existed belong to the owner, as they would
            // have had the owner existed (D-25). RaceBox rides stay unassigned.
            let orphans: Vec<i64> = sqlx::query(
                "UPDATE rides SET default_rider_id = ? WHERE default_rider_id IS NULL AND source IN (?, ?) RETURNING id",
            )
            .bind(id)
            .bind(Source::FitUpload.as_str())
            .bind(Source::GarminSync.as_str())
            .fetch_all(&mut *tx)
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
            for ride in orphans {
                apply_riders(&mut tx, ride).await?;
            }
        }
        tx.commit().await?;
        self.rider(id).await
    }

    pub async fn update_rider(
        &self,
        id: i64,
        name: Option<String>,
        color: Option<String>,
        bike: Option<Option<String>>,
    ) -> Result<Rider> {
        let cur = self.rider(id).await?;
        let name = name.map(|n| n.trim().to_string()).unwrap_or(cur.name);
        let color = color.unwrap_or(cur.color);
        if name.is_empty() || !valid_color(&color) {
            return Err(invalid("a rider needs a name and a colour like #E4572E"));
        }
        sqlx::query("UPDATE riders SET name = ?, color = ?, bike = ? WHERE id = ?")
            .bind(name)
            .bind(color)
            .bind(bike.unwrap_or(cur.bike))
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.rider(id).await
    }

    pub async fn settings(&self) -> Result<Settings> {
        let mut c = self.pool.acquire().await?;
        let ww = setting(&mut c, "watch_wearer_id")
            .await?
            .and_then(|v| v.parse().ok());
        let ow = setting(&mut c, "owner_id")
            .await?
            .and_then(|v| v.parse().ok());
        Ok(Settings {
            watch_wearer: chip(&mut c, ww).await?,
            owner: chip(&mut c, ow).await?,
        })
    }

    pub async fn update_settings(
        &self,
        watch_wearer_id: Option<Option<i64>>,
        owner_id: Option<i64>,
    ) -> Result<Settings> {
        let mut tx = self.pool.begin().await?;
        if let Some(w) = watch_wearer_id {
            if let Some(id) = w {
                chip(&mut tx, Some(id))
                    .await?
                    .ok_or(UserError::NotFound("rider"))?;
            }
            set_setting(&mut tx, "watch_wearer_id", w.map(|i| i.to_string())).await?;
        }
        if let Some(o) = owner_id {
            chip(&mut tx, Some(o))
                .await?
                .ok_or(UserError::NotFound("rider"))?;
            set_setting(&mut tx, "owner_id", Some(o.to_string())).await?;
        }
        tx.commit().await?;
        self.settings().await
    }
}

// ------------------------------------------------------------------ import & compute

fn source_is_garmin(s: &str) -> bool {
    s == Source::FitUpload.as_str() || s == Source::GarminSync.as_str()
}

/// Default rider for a new ride (spec: Riders).
async fn default_rider_for(c: &mut SqliteConnection, source: Source) -> Result<Option<i64>> {
    let owner: Option<i64> = setting(c, "owner_id").await?.and_then(|v| v.parse().ok());
    if source_is_garmin(source.as_str()) {
        let ww: Option<i64> = setting(c, "watch_wearer_id")
            .await?
            .and_then(|v| v.parse().ok());
        return Ok(ww.or(owner));
    }
    let last: Option<i64> = sqlx::query("SELECT default_rider_id FROM rides WHERE source = ? AND default_rider_id IS NOT NULL ORDER BY id DESC LIMIT 1")
        .bind(source.as_str())
        .fetch_optional(&mut *c)
        .await?
        .map(|r| r.get(0));
    Ok(last.or(owner))
}

fn downsample(points: &[Point], max: usize) -> Vec<[f64; 4]> {
    let step = points.len().div_ceil(max).max(1);
    let mut v: Vec<[f64; 4]> = points
        .iter()
        .step_by(step)
        .map(|p| [p.t, p.lat, p.lon, p.speed])
        .collect();
    if let Some(last) = points.last()
        && v.last().is_some_and(|l| l[0] != last.t)
    {
        v.push([last.t, last.lat, last.lon, last.speed]);
    }
    v
}

fn centroid(points: &[Point]) -> LatLon {
    let n = points.len().max(1) as f64;
    LatLon {
        lat: points.iter().map(|p| p.lat).sum::<f64>() / n,
        lon: points.iter().map(|p| p.lon).sum::<f64>() / n,
    }
}

async fn known_track(c: &mut SqliteConnection, id: i64) -> Result<KnownTrack> {
    let r = sqlx::query("SELECT id, gate_json, shape_json, length_m, entry_json, exit_json, zone_confirmed FROM tracks WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *c)
        .await?
        .ok_or(UserError::NotFound("track"))?;
    let entry: Option<String> = r.get(4);
    let exit: Option<String> = r.get(5);
    Ok(KnownTrack {
        id: r.get(0),
        gate: serde_json::from_str(r.get::<&str, _>(1))?,
        shape: serde_json::from_str(r.get::<&str, _>(2))?,
        length_m: r.get(3),
        entry: entry.map(|s| serde_json::from_str(&s)).transpose()?,
        exit: exit.map(|s| serde_json::from_str(&s)).transpose()?,
        zone_confirmed: r.get::<i64, _>(6) != 0,
    })
}

impl App {
    /// Import one file. Spec: dedupe on file hash and source id; corrupt/empty stores nothing;
    /// the raw file, ride and laps land in one transaction.
    pub async fn import(&self, bytes: &[u8], filename: &str) -> UploadResult {
        match self.import_inner(bytes, filename).await {
            Ok((status, id, msg)) => UploadResult {
                filename: filename.to_string(),
                status,
                ride_id: id,
                message: msg,
            },
            Err(e) => UploadResult {
                filename: filename.to_string(),
                status: "error",
                ride_id: None,
                message: Some(format!("{e:#}")),
            },
        }
    }

    async fn import_inner(
        &self,
        bytes: &[u8],
        filename: &str,
    ) -> Result<(&'static str, Option<i64>, Option<String>)> {
        let sha = sha256_hex(bytes);
        if let Some(r) = sqlx::query("SELECT id, deleted_at FROM rides WHERE raw_sha256 = ?")
            .bind(&sha)
            .fetch_optional(&self.pool)
            .await?
        {
            let deleted: Option<String> = r.get(1);
            let msg = deleted.map(|_| "this ride is in the trash; restore it there".to_string());
            return Ok(("duplicate", Some(r.get(0)), msg));
        }
        let received = Utc::now();
        let parsed =
            parse::parse_any(bytes, received).map_err(|e: ParseError| anyhow!(e.to_string()))?;
        if let Some(sid) = &parsed.source_id
            && let Some(r) = sqlx::query("SELECT id FROM rides WHERE source_id = ?")
                .bind(sid)
                .fetch_optional(&self.pool)
                .await?
        {
            return Ok((
                "duplicate",
                Some(r.get(0)),
                Some("the same activity was imported before (another copy of the file)".into()),
            ));
        }
        // 1) original bytes, write-once (idempotent if a crash left it there earlier)
        let stored = self.raw.put(bytes)?;
        debug_assert_eq!(stored, sha);
        // 2) everything else in one transaction
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO raw_files(sha256, size, original_name, received_at) VALUES(?,?,?,?)")
            .bind(&sha)
            .bind(bytes.len() as i64)
            .bind(filename)
            .bind(received.to_rfc3339_opts(SecondsFormat::Millis, true))
            .execute(&mut *tx)
            .await?;
        let rider = default_rider_for(&mut tx, parsed.source).await?;
        let id: i64 = sqlx::query(
            "INSERT INTO rides(raw_sha256, source, source_id, started_at, activity_type, default_rider_id) VALUES(?,?,?,?,?,?) RETURNING id",
        )
        .bind(&sha)
        .bind(parsed.source.as_str())
        .bind(&parsed.source_id)
        .bind(parsed.started_at.to_rfc3339_opts(SecondsFormat::Millis, true))
        .bind(parsed.activity.as_str())
        .bind(rider)
        .fetch_one(&mut *tx)
        .await?
        .get(0);
        compute_with(&mut tx, id, &parsed.points, parsed.activity, true).await?;
        crash_point("in_import_txn");
        tx.commit().await?;
        Ok(("imported", Some(id), None))
    }

    /// Recompute one ride from its raw file (line moved, activity changed, rebuild).
    pub async fn recompute(&self, id: i64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        recompute_in(&mut tx, &self.raw, id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rebuild every ride's derived data from the raw files. Returns the number of rides.
    pub async fn rebuild_all(&self) -> Result<usize> {
        let ids: Vec<i64> = sqlx::query("SELECT id FROM rides ORDER BY id")
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
        for &id in &ids {
            self.recompute(id)
                .await
                .with_context(|| format!("ride {id}"))?;
        }
        Ok(ids.len())
    }
}

async fn recompute_in(c: &mut SqliteConnection, raw: &RawStore, id: i64) -> Result<()> {
    let r = sqlx::query("SELECT raw_sha256, activity_type, r.received_at FROM rides JOIN raw_files r ON r.sha256 = raw_sha256 WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *c)
        .await?
        .ok_or(UserError::NotFound("ride"))?;
    let sha: String = r.get(0);
    let activity = ActivityType::from_str(r.get::<&str, _>(1)).map_err(|e| anyhow!(e))?;
    let received: DateTime<Utc> =
        DateTime::parse_from_rfc3339(r.get::<&str, _>(2))?.with_timezone(&Utc);
    let bytes = raw.get(&sha)?;
    let parsed = parse::parse_any(&bytes, received).map_err(|e| anyhow!(e.to_string()))?;
    compute_with(c, id, &parsed.points, activity, false).await
}

/// Run the pipeline for a ride and replace its derived rows. New tracks/venues are created here.
async fn compute_with(
    c: &mut SqliteConnection,
    id: i64,
    points: &[Point],
    activity: ActivityType,
    is_new: bool,
) -> Result<()> {
    let track_id: Option<i64> = sqlx::query("SELECT track_id FROM rides WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *c)
        .await?
        .get(0);
    let processed = match track_id {
        // A ride keeps its track once assigned; recomputes use that track's stored gate.
        Some(tid) if !is_new => {
            analyze::process_with_track(points, activity, &known_track(c, tid).await?)
        }
        _ => {
            let cen = centroid(points);
            let venues: Vec<(i64, f64, f64, f64)> =
                sqlx::query("SELECT id, lat, lon, radius_m FROM venues")
                    .fetch_all(&mut *c)
                    .await?
                    .iter()
                    .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
                    .collect();
            let venue = venues
                .iter()
                .map(|v| (v.0, haversine(cen, LatLon { lat: v.1, lon: v.2 }), v.3))
                .filter(|v| v.1 <= v.2)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|v| v.0);
            let mut cands = Vec::new();
            if let Some(v) = venue {
                let ids: Vec<i64> =
                    sqlx::query("SELECT id FROM tracks WHERE venue_id = ? AND archived = 0")
                        .bind(v)
                        .fetch_all(&mut *c)
                        .await?
                        .iter()
                        .map(|r| r.get(0))
                        .collect();
                for t in ids {
                    cands.push(known_track(c, t).await?);
                }
            }
            let p = analyze::process(points, activity, &cands);
            let tid = match &p.track {
                TrackDecision::Existing { id, .. } => Some(*id),
                TrackDecision::New => {
                    Some(create_track(c, id, venue, &p.analysis, activity, points).await?)
                }
                TrackDecision::None => None,
            };
            sqlx::query("UPDATE rides SET track_id = ? WHERE id = ?")
                .bind(tid)
                .bind(id)
                .execute(&mut *c)
                .await?;
            p
        }
    };
    write_derived(c, id, &processed.analysis, processed.needs_confirm, points).await
}

async fn create_track(
    c: &mut SqliteConnection,
    ride_id: i64,
    venue: Option<i64>,
    a: &Analysis,
    activity: ActivityType,
    points: &[Point],
) -> Result<i64> {
    // label from the ride's own month (e.g. "Venue 1 Dec 2025"); the user renames it later
    let started_s: String = sqlx::query("SELECT started_at FROM rides WHERE id = ?")
        .bind(ride_id)
        .fetch_one(&mut *c)
        .await?
        .get(0);
    let started = DateTime::parse_from_rfc3339(&started_s)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let venue_id = match venue {
        Some(v) => v,
        None => {
            let n: i64 = sqlx::query("SELECT COUNT(*) FROM venues")
                .fetch_one(&mut *c)
                .await?
                .get(0);
            let cen = if a.shape.is_empty() {
                centroid(points)
            } else {
                centroid(
                    &a.shape
                        .iter()
                        .map(|l| Point {
                            t: 0.0,
                            lat: l.lat,
                            lon: l.lon,
                            speed: 0.0,
                            alt: None,
                        })
                        .collect::<Vec<_>>(),
                )
            };
            sqlx::query("INSERT INTO venues(name, lat, lon, radius_m) VALUES(?,?,?,?) RETURNING id")
                .bind(format!("Venue {}", n + 1))
                .bind(cen.lat)
                .bind(cen.lon)
                .bind(VENUE_RADIUS_M)
                .fetch_one(&mut *c)
                .await?
                .get(0)
        }
    };
    let vname: String = sqlx::query("SELECT name FROM venues WHERE id = ?")
        .bind(venue_id)
        .fetch_one(&mut *c)
        .await?
        .get(0);
    let label = format!("{vname} {}", started.format("%b %Y"));
    let tt: TrackType = activity.default_track_type();
    Ok(sqlx::query("INSERT INTO tracks(venue_id, label, type, kind, gate_json, shape_json, length_m, created_at) VALUES(?,?,?,?,?,?,?,?) RETURNING id")
        .bind(venue_id)
        .bind(label)
        .bind(tt.as_str())
        .bind("season")
        .bind(serde_json::to_string(&a.gate.ok_or_else(|| anyhow!("new track without gate"))?)?)
        .bind(serde_json::to_string(&a.shape)?)
        .bind(a.length_m)
        .bind(now())
        .fetch_one(&mut *c)
        .await?
        .get(0))
}

async fn write_derived(
    c: &mut SqliteConnection,
    id: i64,
    a: &Analysis,
    needs_confirm: bool,
    points: &[Point],
) -> Result<()> {
    let blob = zstd::encode_all(
        serde_json::to_vec(&downsample(points, MAP_POINTS))?.as_slice(),
        9,
    )?;
    sqlx::query(
        "UPDATE rides SET status = ?, duration_s = ?, distance_m = ?, confidence = ?, needs_confirm = ?, zone_entry_s = ?, zone_exit_s = ?,
         gate_json = ?, theoretical_best_s = ?, best_lap_s = ?, motos_json = ?, points_blob = ?, computed_at = ? WHERE id = ?",
    )
    .bind(if a.has_laps() { "laps" } else { "no_laps" })
    .bind(a.duration_s)
    .bind(a.distance_m)
    .bind(a.confidence)
    .bind(needs_confirm as i64)
    .bind(a.zone.map(|z| z.entry_s))
    .bind(a.zone.map(|z| z.exit_s))
    .bind(a.gate.map(|g| serde_json::to_string(&g)).transpose()?)
    .bind(a.theoretical_best_s)
    .bind(a.best_lap().map(|l| l.duration_s))
    .bind(serde_json::to_string(&a.motos)?)
    .bind(blob)
    .bind(now())
    .bind(id)
    .execute(&mut *c)
    .await?;
    sqlx::query("DELETE FROM laps WHERE ride_id = ?")
        .bind(id)
        .execute(&mut *c)
        .await?;
    for l in &a.laps {
        sqlx::query("INSERT INTO laps(ride_id, idx, moto, start_s, end_s, duration_s, kind, reason, sectors_json) VALUES(?,?,?,?,?,?,?,?,?)")
            .bind(id)
            .bind(l.idx as i64)
            .bind(l.moto as i64)
            .bind(l.start_s)
            .bind(l.end_s)
            .bind(l.duration_s)
            .bind(serde_json::to_value(l.kind)?.as_str().unwrap_or("partial").to_string())
            .bind(l.reason.and_then(|r| serde_json::to_value(r).ok().and_then(|v| v.as_str().map(String::from))))
            .bind(l.sectors_s.as_ref().map(serde_json::to_string).transpose()?)
            .execute(&mut *c)
            .await?;
    }
    apply_riders(c, id).await
}

/// Lap rider = latest assignment covering the lap's midpoint, else the ride's default rider.
async fn apply_riders(c: &mut SqliteConnection, id: i64) -> Result<()> {
    sqlx::query(
        "UPDATE laps SET rider_id = COALESCE(
            (SELECT a.rider_id FROM rider_assignments a WHERE a.ride_id = laps.ride_id
               AND (laps.start_s + laps.end_s) / 2 BETWEEN a.start_s AND a.end_s ORDER BY a.id DESC LIMIT 1),
            (SELECT default_rider_id FROM rides WHERE rides.id = laps.ride_id))
         WHERE ride_id = ?",
    )
    .bind(id)
    .execute(&mut *c)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------ reading rides

const RIDE_COLS: &str = "r.id, r.started_at, r.source, r.activity_type, COALESCE(r.duration_s,0), COALESCE(r.distance_m,0), r.track_id, t.label, t.type,
     r.status, (SELECT COUNT(*) FROM laps l WHERE l.ride_id = r.id AND l.kind = 'complete'), r.best_lap_s, r.default_rider_id, r.needs_confirm";

async fn summary_from_row(
    c: &mut SqliteConnection,
    r: &sqlx::sqlite::SqliteRow,
) -> Result<RideSummary> {
    let id: i64 = r.get(0);
    let default_id: Option<i64> = r.get(12);
    let default_rider = chip(c, default_id).await?;
    let lap_riders: Vec<i64> = sqlx::query("SELECT rider_id FROM laps WHERE ride_id = ? AND rider_id IS NOT NULL GROUP BY rider_id ORDER BY MIN(idx)")
        .bind(id)
        .fetch_all(&mut *c)
        .await?
        .iter()
        .map(|r| r.get(0))
        .collect();
    let mut riders = Vec::new();
    if let Some(d) = &default_rider {
        riders.push(d.clone());
    }
    for rid in lap_riders {
        if !riders.iter().any(|x| x.id == rid)
            && let Some(ch) = chip(c, Some(rid)).await?
        {
            riders.push(ch);
        }
    }
    let track_id: Option<i64> = r.get(6);
    Ok(RideSummary {
        id,
        started_at: r.get(1),
        source: r.get(2),
        activity_type: r.get(3),
        duration_s: r.get(4),
        distance_m: r.get(5),
        track: track_id.map(|tid| TrackRef {
            id: tid,
            label: r.get(7),
            track_type: r.get(8),
        }),
        status: r.get(9),
        lap_count: r.get(10),
        best_lap_s: r.get(11),
        riders,
        default_rider,
        needs_confirm: r.get::<i64, _>(13) != 0,
    })
}

impl App {
    pub async fn list_rides(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        trash: bool,
    ) -> Result<Vec<RideSummary>> {
        let mut c = self.pool.acquire().await?;
        let sql = format!(
            "SELECT {RIDE_COLS} FROM rides r LEFT JOIN tracks t ON t.id = r.track_id
             WHERE (r.deleted_at IS NOT NULL) = ? AND (? IS NULL OR substr(r.started_at,1,10) >= ?) AND (? IS NULL OR substr(r.started_at,1,10) <= ?)
             ORDER BY r.started_at DESC"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(trash)
            .bind(from)
            .bind(from)
            .bind(to)
            .bind(to)
            .fetch_all(&mut *c)
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(summary_from_row(&mut c, r).await?);
        }
        Ok(out)
    }

    pub async fn ride_summary(&self, id: i64) -> Result<RideSummary> {
        let mut c = self.pool.acquire().await?;
        let sql = format!(
            "SELECT {RIDE_COLS} FROM rides r LEFT JOIN tracks t ON t.id = r.track_id WHERE r.id = ?"
        );
        let r = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_optional(&mut *c)
            .await?
            .ok_or(UserError::NotFound("ride"))?;
        summary_from_row(&mut c, &r).await
    }

    pub async fn ride_detail(&self, id: i64) -> Result<RideDetail> {
        let summary = self.ride_summary(id).await?;
        let mut c = self.pool.acquire().await?;
        let r = sqlx::query("SELECT motos_json, theoretical_best_s, confidence, zone_entry_s, zone_exit_s, gate_json, points_blob, best_lap_s FROM rides WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
        let best: Option<f64> = r.get(7);
        let lap_rows = sqlx::query("SELECT idx, moto, start_s, end_s, duration_s, kind, reason, rider_id, sectors_json FROM laps WHERE ride_id = ? ORDER BY idx")
            .bind(id)
            .fetch_all(&mut *c)
            .await?;
        let mut laps = Vec::new();
        for l in &lap_rows {
            let kind: String = l.get(5);
            let dur: f64 = l.get(4);
            let sectors: Option<String> = l.get(8);
            laps.push(LapOut {
                idx: l.get(0),
                moto: l.get(1),
                start_s: l.get(2),
                end_s: l.get(3),
                duration_s: dur,
                delta_to_best_s: (kind == "complete")
                    .then_some(())
                    .and(best.map(|b| dur - b)),
                kind,
                reason: l.get(6),
                rider: chip(&mut c, l.get(7)).await?,
                sectors_s: sectors.map(|s| serde_json::from_str(&s)).transpose()?,
            });
        }
        let best_lap = laps
            .iter()
            .filter(|l| l.kind == "complete")
            .min_by(|a, b| a.duration_s.total_cmp(&b.duration_s))
            .cloned();
        let motos: Option<String> = r.get(0);
        let blob: Option<Vec<u8>> = r.get(6);
        let points: Vec<[f64; 4]> = match blob {
            Some(b) => serde_json::from_slice(&zstd::decode_all(b.as_slice())?)?,
            None => vec![],
        };
        let (ze, zx): (Option<f64>, Option<f64>) = (r.get(3), r.get(4));
        let gate: Option<String> = r.get(5);
        Ok(RideDetail {
            summary,
            laps,
            motos: motos
                .map(|m| serde_json::from_str(&m))
                .transpose()?
                .unwrap_or_default(),
            best_lap,
            theoretical_best_s: r.get(1),
            confidence: r.get::<Option<f64>, _>(2).unwrap_or(0.0),
            zone: ze
                .zip(zx)
                .map(|(entry_s, exit_s)| ZoneOut { entry_s, exit_s }),
            gate: gate.map(|g| serde_json::from_str(&g)).transpose()?,
            points,
        })
    }
}

// ------------------------------------------------------------------ rider assignment

impl App {
    /// Whole rides: default rider + every lap (clears lap-level choices). Idempotent.
    pub async fn assign_rides(&self, ride_ids: &[i64], rider_id: i64) -> Result<Vec<RideSummary>> {
        self.rider(rider_id).await?;
        let mut tx = self.pool.begin().await?;
        for &id in ride_ids {
            let n = sqlx::query(
                "UPDATE rides SET default_rider_id = ? WHERE id = ? AND deleted_at IS NULL",
            )
            .bind(rider_id)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if n == 0 {
                return Err(UserError::NotFound("ride").into());
            }
            sqlx::query("DELETE FROM rider_assignments WHERE ride_id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            apply_riders(&mut tx, id).await?;
        }
        tx.commit().await?;
        let mut out = Vec::new();
        for &id in ride_ids {
            out.push(self.ride_summary(id).await?);
        }
        Ok(out)
    }

    /// Some laps (by index) or one moto get a rider. Stored as time ranges. Idempotent.
    pub async fn assign_laps(
        &self,
        ride_id: i64,
        lap_idxs: Option<Vec<i64>>,
        moto: Option<i64>,
        rider_id: i64,
    ) -> Result<RideDetail> {
        self.rider(rider_id).await?;
        let mut tx = self.pool.begin().await?;
        let ranges: Vec<(f64, f64)> = match (lap_idxs, moto) {
            (Some(idxs), _) if !idxs.is_empty() => {
                let mut v = Vec::new();
                for i in idxs {
                    let r = sqlx::query(
                        "SELECT start_s, end_s FROM laps WHERE ride_id = ? AND idx = ?",
                    )
                    .bind(ride_id)
                    .bind(i)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(UserError::NotFound("lap"))?;
                    v.push((r.get(0), r.get(1)));
                }
                v
            }
            (_, Some(m)) => {
                let r = sqlx::query(
                    "SELECT MIN(start_s), MAX(end_s) FROM laps WHERE ride_id = ? AND moto = ?",
                )
                .bind(ride_id)
                .bind(m)
                .fetch_one(&mut *tx)
                .await?;
                let (a, b): (Option<f64>, Option<f64>) = (r.get(0), r.get(1));
                vec![a.zip(b).ok_or(UserError::NotFound("moto"))?]
            }
            _ => return Err(invalid("send lap_idxs or moto")),
        };
        for (a, b) in ranges {
            // the same range again replaces, so repeating is a no-op
            sqlx::query(
                "DELETE FROM rider_assignments WHERE ride_id = ? AND start_s = ? AND end_s = ?",
            )
            .bind(ride_id)
            .bind(a)
            .bind(b)
            .execute(&mut *tx)
            .await?;
            sqlx::query("INSERT INTO rider_assignments(ride_id, start_s, end_s, rider_id, created_at) VALUES(?,?,?,?,?)")
                .bind(ride_id)
                .bind(a)
                .bind(b)
                .bind(rider_id)
                .bind(now())
                .execute(&mut *tx)
                .await?;
        }
        apply_riders(&mut tx, ride_id).await?;
        tx.commit().await?;
        self.ride_detail(ride_id).await
    }

    pub async fn set_activity(&self, ride_id: i64, activity: &str) -> Result<RideDetail> {
        let a = ActivityType::from_str(activity).map_err(invalid)?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE rides SET activity_type = ?, activity_override = 1 WHERE id = ?")
            .bind(a.as_str())
            .bind(ride_id)
            .execute(&mut *tx)
            .await?;
        recompute_in(&mut tx, &self.raw, ride_id).await?;
        tx.commit().await?;
        self.ride_detail(ride_id).await
    }

    /// Store the confirmed entry/exit on the ride's track and recompute every ride on it.
    pub async fn confirm_zone(
        &self,
        ride_id: i64,
        entry_s: f64,
        exit_s: f64,
    ) -> Result<RideDetail> {
        if entry_s.partial_cmp(&exit_s) != Some(std::cmp::Ordering::Less) {
            return Err(invalid("entry must be before exit"));
        }
        let r = sqlx::query("SELECT track_id, raw_sha256 FROM rides WHERE id = ?")
            .bind(ride_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(UserError::NotFound("ride"))?;
        let track_id: i64 = r
            .get::<Option<i64>, _>(0)
            .ok_or_else(|| invalid("this ride has no track"))?;
        let parsed = parse::parse_any(&self.raw.get(r.get::<&str, _>(1))?, Utc::now())
            .map_err(|e| anyhow!(e.to_string()))?;
        let (en, ex) = (
            analyze::position_at(&parsed.points, entry_s),
            analyze::position_at(&parsed.points, exit_s),
        );
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE tracks SET entry_json = ?, exit_json = ?, zone_confirmed = 1 WHERE id = ?",
        )
        .bind(serde_json::to_string(&en)?)
        .bind(serde_json::to_string(&ex)?)
        .bind(track_id)
        .execute(&mut *tx)
        .await?;
        let ids: Vec<i64> = sqlx::query("SELECT id FROM rides WHERE track_id = ?")
            .bind(track_id)
            .fetch_all(&mut *tx)
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
        for id in ids {
            recompute_in(&mut tx, &self.raw, id).await?;
        }
        tx.commit().await?;
        self.ride_detail(ride_id).await
    }
}

// ------------------------------------------------------------------ trash

impl App {
    pub async fn delete_ride(&self, id: i64) -> Result<()> {
        let n = sqlx::query("UPDATE rides SET deleted_at = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            self.ride_summary(id).await?; // 404 if missing, else already in trash = no-op
        }
        Ok(())
    }

    pub async fn restore_ride(&self, id: i64) -> Result<RideSummary> {
        sqlx::query("UPDATE rides SET deleted_at = NULL WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.ride_summary(id).await
    }

    /// Permanently delete trashed rides and their raw files. DB first (one transaction), files after.
    pub async fn empty_trash(&self) -> Result<usize> {
        let mut tx = self.pool.begin().await?;
        let shas: Vec<String> =
            sqlx::query("SELECT raw_sha256 FROM rides WHERE deleted_at IS NOT NULL")
                .fetch_all(&mut *tx)
                .await?
                .iter()
                .map(|r| r.get(0))
                .collect();
        sqlx::query("DELETE FROM rides WHERE deleted_at IS NOT NULL")
            .execute(&mut *tx)
            .await?;
        for s in &shas {
            sqlx::query("DELETE FROM raw_files WHERE sha256 = ?")
                .bind(s)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        for s in &shas {
            self.raw.remove(s)?;
        }
        Ok(shas.len())
    }
}

// ------------------------------------------------------------------ tracks

impl App {
    pub async fn tracks(&self) -> Result<Vec<Track>> {
        let rows = sqlx::query(
            "SELECT t.id, t.venue_id, v.name, t.label, t.type, t.kind, t.length_m, t.gate_json, t.zone_confirmed,
                    (SELECT COUNT(*) FROM rides r WHERE r.track_id = t.id AND r.deleted_at IS NULL),
                    (SELECT MIN(started_at) FROM rides r WHERE r.track_id = t.id AND r.deleted_at IS NULL),
                    (SELECT MAX(started_at) FROM rides r WHERE r.track_id = t.id AND r.deleted_at IS NULL)
             FROM tracks t JOIN venues v ON v.id = t.venue_id WHERE t.archived = 0 ORDER BY 12 DESC, t.id DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                Ok(Track {
                    id: r.get(0),
                    venue_id: r.get(1),
                    venue_name: r.get(2),
                    label: r.get(3),
                    track_type: r.get(4),
                    kind: r.get(5),
                    length_m: r.get(6),
                    gate: serde_json::from_str(r.get::<&str, _>(7))?,
                    zone_confirmed: r.get::<i64, _>(8) != 0,
                    ride_count: r.get(9),
                    first_ride: r.get(10),
                    last_ride: r.get(11),
                })
            })
            .collect()
    }

    pub async fn track(&self, id: i64) -> Result<Track> {
        self.tracks()
            .await?
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| UserError::NotFound("track").into())
    }

    pub async fn update_track(
        &self,
        id: i64,
        label: Option<String>,
        track_type: Option<String>,
        kind: Option<String>,
    ) -> Result<Track> {
        let cur = self.track(id).await?;
        let label = label.map(|l| l.trim().to_string()).unwrap_or(cur.label);
        let tt = track_type.unwrap_or(cur.track_type);
        let kind = kind.unwrap_or(cur.kind);
        if label.is_empty() {
            return Err(invalid("a track needs a label"));
        }
        TrackType::from_str(&tt).map_err(invalid)?;
        if !["permanent", "season", "one_off"].contains(&kind.as_str()) {
            return Err(invalid("kind must be permanent, season or one_off"));
        }
        sqlx::query("UPDATE tracks SET label = ?, type = ?, kind = ? WHERE id = ?")
            .bind(label)
            .bind(tt)
            .bind(kind)
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.track(id).await
    }

    pub async fn rename_venue(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("a venue needs a name"));
        }
        let n = sqlx::query("UPDATE venues SET name = ? WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(UserError::NotFound("venue").into());
        }
        Ok(())
    }

    /// Move the start/finish line; every ride on the track is recomputed in one transaction.
    pub async fn set_gate(&self, id: i64, gate: Gate) -> Result<Track> {
        let len = haversine(gate.a, gate.b);
        if !(2.0..=100.0).contains(&len) {
            return Err(invalid("the line must be between 2 m and 100 m long"));
        }
        let mut tx = self.pool.begin().await?;
        let n = sqlx::query("UPDATE tracks SET gate_json = ? WHERE id = ?")
            .bind(serde_json::to_string(&gate)?)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(UserError::NotFound("track").into());
        }
        let ids: Vec<i64> = sqlx::query("SELECT id FROM rides WHERE track_id = ?")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
        for rid in ids {
            recompute_in(&mut tx, &self.raw, rid).await?;
        }
        tx.commit().await?;
        self.track(id).await
    }

    pub async fn history(&self, rider_id: i64) -> Result<History> {
        let rider = self.rider(rider_id).await?;
        let rows = sqlx::query(
            "SELECT r.track_id, r.id, r.started_at, MIN(l.duration_s), COUNT(*), AVG(l.duration_s), AVG(l.duration_s * l.duration_s)
             FROM laps l JOIN rides r ON r.id = l.ride_id
             WHERE l.rider_id = ? AND l.kind = 'complete' AND r.deleted_at IS NULL AND r.track_id IS NOT NULL
             GROUP BY r.track_id, r.id ORDER BY r.started_at",
        )
        .bind(rider_id)
        .fetch_all(&self.pool)
        .await?;
        let all = self.tracks().await?;
        let mut out: Vec<HistoryTrack> = Vec::new();
        for r in &rows {
            let tid: i64 = r.get(0);
            let n: i64 = r.get(4);
            let (mean, sq): (f64, f64) = (r.get(5), r.get(6));
            let hr = HistoryRide {
                ride_id: r.get(1),
                started_at: r.get(2),
                best_s: r.get(3),
                complete_laps: n,
                stddev_s: (n >= 2)
                    .then(|| ((sq - mean * mean).max(0.0) * n as f64 / (n - 1) as f64).sqrt()),
            };
            match out.iter_mut().find(|h| h.track.id == tid) {
                Some(h) => h.rides.push(hr),
                None => {
                    let Some(track) = all.iter().find(|t| t.id == tid).cloned() else {
                        continue;
                    };
                    out.push(HistoryTrack {
                        track,
                        pb_s: None,
                        pb_ride_id: None,
                        rides: vec![hr],
                    })
                }
            }
        }
        for h in &mut out {
            if let Some(b) = h.rides.iter().min_by(|a, b| a.best_s.total_cmp(&b.best_s)) {
                h.pb_s = Some(b.best_s);
                h.pb_ride_id = Some(b.ride_id);
            }
        }
        // grouped by venue, venues with the newest activity first
        out.sort_by(|a, b| {
            let la = a
                .rides
                .last()
                .map(|r| r.started_at.clone())
                .unwrap_or_default();
            let lb = b
                .rides
                .last()
                .map(|r| r.started_at.clone())
                .unwrap_or_default();
            a.track.venue_id.cmp(&b.track.venue_id).then(lb.cmp(&la))
        });
        let venue_last = |v: i64, out: &[HistoryTrack]| {
            out.iter()
                .filter(|h| h.track.venue_id == v)
                .filter_map(|h| h.rides.last().map(|r| r.started_at.clone()))
                .max()
        };
        let keys: Vec<(i64, Option<String>)> = out
            .iter()
            .map(|h| (h.track.venue_id, venue_last(h.track.venue_id, &out)))
            .collect();
        let mut idx: Vec<usize> = (0..out.len()).collect();
        idx.sort_by(|&a, &b| keys[b].1.cmp(&keys[a].1).then(keys[a].0.cmp(&keys[b].0)));
        let sorted = idx.into_iter().map(|i| out[i].clone()).collect();
        Ok(History {
            rider,
            tracks: sorted,
        })
    }
}

// ------------------------------------------------------------------ integrity

impl App {
    /// PRAGMA integrity_check + re-hash every raw file + DB/file cross-check. Never repairs.
    pub async fn integrity_check(&self) -> Result<Integrity> {
        let mut problems = Vec::new();
        let r: String = sqlx::query("PRAGMA integrity_check")
            .fetch_one(&self.pool)
            .await?
            .get(0);
        if r != "ok" {
            problems.push(format!("database: {r}"));
        }
        let shas: Vec<String> = sqlx::query("SELECT sha256 FROM raw_files")
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(|r| r.get(0))
            .collect();
        for s in &shas {
            match self.raw.verify(s) {
                Ok(true) => {}
                Ok(false) => problems.push(format!("raw file {s} does not match its checksum")),
                Err(e) => problems.push(format!("raw file {s} unreadable: {e}")),
            }
        }
        let on_disk = self.raw.list()?;
        let orphans = on_disk.iter().filter(|s| !shas.contains(s)).count();
        // orphans are harmless (a crash between file write and DB commit); they are kept, not deleted
        let ok = problems.is_empty();
        let mut msg = problems.join("; ");
        if orphans > 0 {
            if !msg.is_empty() {
                msg.push_str("; ");
            }
            msg.push_str(&format!(
                "{orphans} raw file(s) not linked to a ride (kept; re-upload links them)"
            ));
        }
        let message = (!msg.is_empty()).then_some(msg);
        let at = now();
        sqlx::query("INSERT INTO integrity(id, checked_at, ok, message) VALUES(1,?,?,?) ON CONFLICT(id) DO UPDATE SET checked_at = excluded.checked_at, ok = excluded.ok, message = excluded.message")
            .bind(&at)
            .bind(ok as i64)
            .bind(&message)
            .execute(&self.pool)
            .await?;
        Ok(Integrity {
            ok,
            checked_at: Some(at),
            message,
        })
    }

    pub async fn last_integrity(&self) -> Result<Integrity> {
        Ok(
            match sqlx::query("SELECT checked_at, ok, message FROM integrity WHERE id = 1")
                .fetch_optional(&self.pool)
                .await?
            {
                Some(r) => Integrity {
                    checked_at: r.get(0),
                    ok: r.get::<i64, _>(1) != 0,
                    message: r.get(2),
                },
                None => Integrity {
                    ok: true,
                    checked_at: None,
                    message: None,
                },
            },
        )
    }

    /// Ride fingerprints for rebuild comparisons: (ride id, lap idx, kind, duration rounded to ms).
    pub async fn lap_fingerprint(&self) -> Result<Vec<(i64, i64, String, i64)>> {
        Ok(sqlx::query("SELECT ride_id, idx, kind, CAST(ROUND(duration_s * 1000) AS INTEGER) FROM laps ORDER BY ride_id, idx")
            .fetch_all(&self.pool)
            .await?
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
            .collect())
    }

    pub async fn ride_count(&self) -> Result<i64> {
        Ok(sqlx::query("SELECT COUNT(*) FROM rides")
            .fetch_one(&self.pool)
            .await?
            .get(0))
    }

    /// Delete only derived data (laps + derived ride columns); used to prove rebuild works.
    pub async fn wipe_derived(&self) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM laps").execute(&mut *tx).await?;
        sqlx::query("UPDATE rides SET status='no_laps', duration_s=NULL, distance_m=NULL, confidence=NULL, needs_confirm=0, zone_entry_s=NULL, zone_exit_s=NULL, gate_json=NULL, theoretical_best_s=NULL, best_lap_s=NULL, motos_json=NULL, points_blob=NULL, computed_at=NULL")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
