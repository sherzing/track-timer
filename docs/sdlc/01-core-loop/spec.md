status: accepted 2026-12-15 — backs intent.md (01 core loop)

> **Split 2026-12-15 (D-24):** Garmin **auto-sync** (the Rust login, check 6, the token parts of check 5, the sync part of check 12) and the track **merge / split / move / archive** actions (part of check 10, step 6 of Auto track) moved to slice 02 (epic tt-1rj). In slice 01, Garmin rides come in by **.fit upload**, keeping their activity type.

# Spec — 01 core loop

## Shape
- **Flutter app**, one codebase. Slice 1 ships the **Flutter web build, installable as a PWA** on iPhone, Android and desktop. Native iOS/Android builds of the same code come in a later slice (needed for live Bluetooth).
- **Rust API (axum) + SQLite** (one file, no DB server; backups via Litestream or a file copy) on a public cloud host, behind HTTPS and one family login. GPS points are stored per ride as a compressed blob, not as rows.
- Pipeline: `ingest → normalise points → match/create track → trim to track zone → start/finish → laps → stats`. It is rule-based and repeatable (same input → same laps). No LLM. Where the rules are unsure, it scores its confidence and asks you once (see *Track zone*).

## Activities
- Every ride has an **activity type** (motocross, cycling, mtb, running, …) taken from the source and editable.
- The lap engine works for **any loop** (MX track, running track, pump track). Thresholds (pit stop, moto gap, line radius) come from a per-activity profile; motocross is tuned and tested in this slice, the others get sensible defaults.
- Non-loop rides (a road run, a bike tour) are stored with their map, distance and time, and are shown as "no laps detected". Best efforts and segments are a later slice.

## Ingest
| Source | Path in slice 1 | Notes |
|---|---|---|
| Garmin (all GPS activities) | **Auto-sync** through Garmin Connect: an unofficial SSO/OAuth login (MFA included) **ported to Rust**, which we maintain ourselves. The user logs in once in the app. The server keeps **only the encrypted tokens**, never the password. | Polls for new GPS activities of every type and keeps the type. |
| Garmin fallback | Upload a `.fit` file | Same parser (Rust `fitparser`). Used for test fixtures and whenever sync is broken. |
| RaceBox Mini S | Upload the CSV exported from the RaceBox app/cloud (VBO/GPX if CSV is unavailable) | Mini S records standalone. Live BLE is a later slice. |

## Riders
- A family account manages **riders**: a name, a colour, and optionally the bike.
- Every ride has a **default rider**, and every **lap belongs to exactly one rider** (the ride's default unless set otherwise). Defaults only, every ride can be reassigned: a Garmin ride goes to **whoever currently wears the watch** (the owner unless you switch it, e.g. "watch is with Kid A today"; new synced rides go to them until you switch back); a RaceBox ride goes to the **last rider used with that source**. Rides imported before any rider exists show "no rider"; when the first rider (the owner) is added, the watch rides among them go to the owner, and RaceBox rides stay unassigned (D-25).
- **Whole rides:** you can multi-select rides (e.g. "all of Saturday's RaceBox rides") or a single ride of a day (e.g. the one Garmin ride where a kid wore the watch) and set a rider for all of them in one action. This sets the rider of every lap in those rides.
- **Some laps:** in the ride view you can select laps or a whole moto and set a rider for just those (e.g. laps 4–5 of the parent's ride, ridden behind a kid, go to the kid). A watch handover in the pits (> 60 s stop) shows up as a new moto, so it's one tap.
- The ride list shows a chip for every rider who has laps in the ride.
- Best laps, PBs, history and consistency are computed **per lap's rider**, so laps ridden behind a kid never count toward the parent's stats, and vice versa.
- Changing a rider moves those laps and PBs to that rider. Doing the same assignment again changes nothing (idempotent).

## Tracks: detected once, stored, versioned
- A **venue** is a place (geofence, auto-named from the nearest place, editable), e.g. *Dubai Autodrome*, *DMX*, *MX Ride*.
- A **track** is one layout at a venue, with its own shape, start/finish line, confirmed entry/exit, and a **label**, e.g. *DMX season 26/27*, *MX Ride supercross 26/27*, *MX Ride desert track*. A venue can hold several tracks at once (supercross and MX side by side) and over time (a new season layout, a new desert race).
- Track **type**: what kind of track it is: `circuit` (asphalt, e.g. Yas, Dubai Autodrome), `motocross`, `supercross`, `enduro/desert`, `running track`, `pump track`, `other`. It is proposed from the activity type and the venue (editable), and is shown and filterable everywhere, so tracks stay distinguishable if more people ever use the app. Type and kind are independent (a `motocross` track can be `season`).
- Track **kind**: `permanent` (circuits like Yas or the Autodrome, never change), `season` (relaid about once a year) or `one-off` (a desert race). The kind only sorts and archives; matching always works on the shape.
- Lap times, best laps and PBs are compared **within one track**. The rider view also shows a venue's older tracks, so you see this season next to the last one.

## Auto track and auto start/finish (the core)
1. **Track zone (entry/exit trimming):** the track loop is the part of the trace you pass repeatedly (≥ 3 passes in the same direction). Everything before the first pass and after the last pass (parking lot, access road, joining just after a jump, leaving before it) is trimmed off as *off-track*; the first and last partial pieces on the loop become the out-lap and in-lap. Each ride gets a **confidence score** (0–1) from how cleanly the loop separates from the rest.
2. **Track match:** find the venue by geofence, then compare the ride's loop shape with that venue's tracks (mean distance between the loop centrelines ≤ 5 m and length within 5 %). On a match, reuse that track's **stored line and confirmed entry/exit**, so lap times stay comparable across rides and riders. With no match, the session's loop becomes a **new track** at that venue (labelled `<venue> <month year>`, rename it to e.g. *DMX season 26/27*). Tracks are only detected once, never per ride.
3. **Line detection on a new track:** find the point the rider passes most often in the same direction (radius 8 m, heading ±45°, passes ≥ 30 s apart). Prefer high-speed straights. Place the line perpendicular to the heading there. The line is a **gate**, not a point: it spans the track width (4–5 m on MX) plus a margin for GPS error on each side (default 20 m long for 1 Hz Garmin, tunable per track type), so a crossing counts wherever the rider is across the track. Crossing times are interpolated between GPS points.
4. **Confirm when unsure:** below the confidence threshold (start at 0.7), or when the shape match is borderline, the ride view shows the proposed entry/exit and track on the map and asks for **one tap to confirm or fix it**. The answer is stored on the track and reused.
5. **Laps:** a crossing in the right direction closes a lap. The out-lap, the in-lap, pit stops (stopped > 20 s) and off-loop laps are flagged `partial` and excluded from best laps and stats. A gap of more than 60 s off-track splits the session into **motos**.
6. **Override:** you can drag the line, **merge** two tracks ("these are the same layout", e.g. a small mid-season change created a second one), **split** off a new track ("the layout changed from this ride on"), or move a ride to another track. Affected rides are recomputed. All optional, never required.

## Data safety (never corrupt or lose data)
- **Raw files are sacred:** every source file (Garmin .fit, RaceBox CSV) is stored **byte-for-byte as received**, write-once, with its SHA-256. The app never edits, rewrites or re-encodes it. Everything else (points, tracks, laps, PBs) is **derived** and can be rebuilt from the raw files at any time.
- **Atomic writes:** a file is written to a temp path, fsynced, its hash verified, then renamed into place. An import commits raw file + ride + laps in one SQLite transaction (WAL mode). A crash, a full disk or a killed process leaves either the whole ride or nothing, never half.
- **Read-only to the outside:** the app only reads from Garmin Connect and never writes, edits or deletes anything there. Uploaded originals on your phone are never touched.
- **No silent deletes:** deleting a ride moves it to a trash for 30 days; raw files are kept until the trash is emptied by you.
- **Backups:** continuous off-host replication of the SQLite DB (Litestream) plus a daily copy of the raw files to a second location. Every schema migration takes a backup first. A restore is tested before the first deploy.
- **Checked, not assumed:** a daily job runs `PRAGMA integrity_check` and re-hashes the raw files; any mismatch shows a banner and is never "repaired" by overwriting.

## Views (phone first)
- **Day / ride list**, grouped by date, with rider chips and a multi-select for rider assignment.
- **Ride:** a lap table (time, Δ to best, partial flag), best lap, **theoretical best** (from 4 auto-split equal-length segments), the map with the selected lap coloured by speed, and the motos.
- **Tracks:** venues with their tracks (label, type, kind, first/last ride), rename, merge, split, archive one-offs.
- **Rider:** history per track (grouped by venue, older tracks of a venue alongside), PB per track, and a consistency line (std-dev of complete laps per ride).

## Acceptance checks
Golden set: **≥ 10 real rides** from our own Garmin (MX) and RaceBox Mini S, including **≥ 2 from the local track that start in the parking lot and join/leave mid-loop**, each with reference lap times from a manually set start/finish line (another lap-timer app or a stopwatch) (`tests/golden/`).
1. Lap **count** matches the reference on ≥ 9/10 golden rides, with no manual input.
2. Lap **time**: within **±1.0 s** for Garmin (1 Hz) and **±0.2 s** for RaceBox (25 Hz) per complete lap, on rides where the counts match (starting targets; tuned from the golden report, see check 3).
3. A second ride at the same track reuses the stored line gate (the stored line itself never moves between rides unless you move it). A crossing counts anywhere across the gate: laps ridden on the inside, middle or outside of a 4–5 m track, with typical 1 Hz GPS scatter, are all detected. The golden report (`reports/golden.md`) shows per ride the lap-time error and how far each crossing was from the gate centre, so the gate length and tolerances in check 2 are tuned on your real Garmin data before the slice closes.
4. Re-importing the same activity or file creates **no duplicate** (dedupe on source id or file hash).
5. Failure states: a corrupt or empty file gives a readable error and stores nothing. A ride with < 2 laps is stored as "no laps detected" with its map. An expired Garmin token shows a banner "Reconnect Garmin", and FIT upload still works.
6. Partial states: a Garmin sync interrupted mid-run resumes without duplicating or losing rides.
7. Rider reassignment across 5 selected rides updates the lists and PBs everywhere in one action. Repeating it is a no-op.
8. Lap-level: on one Garmin ride, assigning 2 laps (or one moto) to a kid moves exactly those laps into the kid's history and PB and out of the owner's; the ride shows both rider chips. Repeating it is a no-op. A later whole-ride assignment overrides it for all laps.
9. Track zone: on the parking-lot golden rides, the trimmed out-lap and in-lap are flagged partial and no off-track time ends up in a complete lap. Rides below the confidence threshold ask for confirmation; after one confirm, the next ride on that track needs none.
10. Tracks: a second ride on the same layout matches the existing track (no new track). A new track gets a proposed type (motocross for an MX ride, circuit at an asphalt venue) that you can change. A ride on a changed layout at the same venue (golden ride, or a fixture with one section moved ≥ 20 m) creates a new track there, and the old track's PBs are untouched. Two tracks at one venue on the same day each get their own rides. Renaming, merging and splitting recompute the affected rides, and repeating them is a no-op.
11. Riders/watch: switching "who wears the watch" to a kid sends the next synced Garmin rides to the kid; one ride of a day can be reassigned on its own without touching the others.
12. Activities: a Garmin cycling or running activity syncs with its type; a running-track ride gets laps; a road run is stored with its map as "no laps detected" and never touches MX stats or PBs.
13. The Flutter web build installs on iPhone (Safari) and Android (Chrome). The ride view is usable at 375 px width with gloves-off taps (targets ≥ 44 px).
14. Security: HTTPS only. The Garmin token is encrypted at rest with a key that isn't in the repo. There's no public signup. The security review (`tlb-security-review`) passes before the first deploy.
15. Data safety: killing the server mid-import, mid-sync and mid-migration (tested) leaves no half ride and no damaged file; every raw file still matches its SHA-256. Deleting all derived data and rebuilding from the raw files gives the same laps. A backup restore on a fresh host brings back every ride. Nothing is ever written to Garmin Connect.

## Stop / rethink if
- Auto-detection misses check 1 on more than 2 of 10 golden rides after the algorithm bead. Then rethink before building the UI on top of it.
- The Rust Garmin login takes more than ~2 days to get working (MFA included), or breaks repeatedly. Then ship FIT upload only in slice 1 and decide: Python `garth` sidecar, or apply for the official Garmin API. This is a decision for you.
- The track-zone confidence asks for confirmation on more than half of the golden rides. Then rethink the trimming rule before building the UI.

## Sign-off (full track)
Only you: you own the data and the Garmin account, and you're the kids' guardian. There's a ToS risk with the unofficial Garmin access: accepted by you on 2026-12-15 (D-5).
