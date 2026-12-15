-- track-timer schema v1. User decisions live in riders, settings, venues/tracks (labels, gates,
-- confirmations), rides (rider, activity override, track) and rider_assignments. Everything marked
-- "derived" is rebuilt from the raw files by `track-timer rebuild`.
PRAGMA foreign_keys = ON;

CREATE TABLE riders (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    color TEXT NOT NULL,
    bike TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT
);

-- Write-once originals. The bytes live in the raw store at <data>/raw/<aa>/<sha256>.
CREATE TABLE raw_files (
    sha256 TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    original_name TEXT,
    received_at TEXT NOT NULL
);

CREATE TABLE venues (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    lat REAL NOT NULL,
    lon REAL NOT NULL,
    radius_m REAL NOT NULL
);

CREATE TABLE tracks (
    id INTEGER PRIMARY KEY,
    venue_id INTEGER NOT NULL REFERENCES venues(id),
    label TEXT NOT NULL,
    type TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'season',
    gate_json TEXT NOT NULL,
    shape_json TEXT NOT NULL,
    length_m REAL NOT NULL,
    entry_json TEXT,
    exit_json TEXT,
    zone_confirmed INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE rides (
    id INTEGER PRIMARY KEY,
    raw_sha256 TEXT NOT NULL UNIQUE REFERENCES raw_files(sha256),
    source TEXT NOT NULL,
    source_id TEXT UNIQUE,
    started_at TEXT NOT NULL,
    activity_type TEXT NOT NULL,
    activity_override INTEGER NOT NULL DEFAULT 0,
    default_rider_id INTEGER REFERENCES riders(id),
    track_id INTEGER REFERENCES tracks(id),
    deleted_at TEXT,
    -- derived
    status TEXT NOT NULL DEFAULT 'no_laps',
    duration_s REAL,
    distance_m REAL,
    confidence REAL,
    needs_confirm INTEGER NOT NULL DEFAULT 0,
    zone_entry_s REAL,
    zone_exit_s REAL,
    gate_json TEXT,
    theoretical_best_s REAL,
    best_lap_s REAL,
    motos_json TEXT,
    points_blob BLOB,
    computed_at TEXT
);
CREATE INDEX rides_started ON rides(started_at);
CREATE INDEX rides_track ON rides(track_id);

-- derived
CREATE TABLE laps (
    ride_id INTEGER NOT NULL REFERENCES rides(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    moto INTEGER NOT NULL,
    start_s REAL NOT NULL,
    end_s REAL NOT NULL,
    duration_s REAL NOT NULL,
    kind TEXT NOT NULL,
    reason TEXT,
    sectors_json TEXT,
    rider_id INTEGER REFERENCES riders(id),
    PRIMARY KEY (ride_id, idx)
);
CREATE INDEX laps_rider ON laps(rider_id, kind);

-- Per-lap rider choices as time ranges, so they survive recomputes (line moved etc.).
CREATE TABLE rider_assignments (
    id INTEGER PRIMARY KEY,
    ride_id INTEGER NOT NULL REFERENCES rides(id) ON DELETE CASCADE,
    start_s REAL NOT NULL,
    end_s REAL NOT NULL,
    rider_id INTEGER NOT NULL REFERENCES riders(id),
    created_at TEXT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);

CREATE TABLE integrity (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    checked_at TEXT NOT NULL,
    ok INTEGER NOT NULL,
    message TEXT
);
