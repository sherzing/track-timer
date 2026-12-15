status: draft — backs intent.md (01 core loop)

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
- Every ride has a **default rider**, and every **lap belongs to exactly one rider** (the ride's default unless set otherwise). Defaults: a Garmin ride goes to the watch owner; a RaceBox ride goes to the **last rider used with that source**.
- **Whole rides:** you can multi-select rides (e.g. "all of Saturday's RaceBox rides", or a Garmin ride where a kid wore the watch) and set a rider for all of them in one action. This sets the rider of every lap in those rides.
- **Some laps:** in the ride view you can select laps or a whole moto and set a rider for just those (e.g. laps 4–5 of the parent's ride, ridden behind a kid, go to the kid). A watch handover in the pits (> 60 s stop) shows up as a new moto, so it's one tap.
- The ride list shows a chip for every rider who has laps in the ride.
- Best laps, PBs, history and consistency are computed **per lap's rider**, so laps ridden behind a kid never count toward the parent's stats, and vice versa.
- Changing a rider moves those laps and PBs to that rider. Doing the same assignment again changes nothing (idempotent).

## Auto track and auto start/finish (the core)
1. **Track match:** if the ride's points fall inside a known track's geofence, reuse that track and **its stored start/finish line**, so lap times are comparable across rides and riders. Otherwise create a new track (name it automatically from the nearest place, editable).
2. **Track zone (entry/exit trimming):** the track is the part of the trace you pass repeatedly (≥ 3 passes in the same direction). Everything before the first pass and after the last pass (parking lot, access road, joining just after a jump, leaving before it) is trimmed off as *off-track*; the first and last partial pieces on the loop become the out-lap and in-lap. Each ride gets a **confidence score** (0–1) from how cleanly the loop separates from the rest. Below the threshold (start at 0.7), the ride view shows the proposed entry/exit on the map and asks for **one tap to confirm or move it**. The answer is stored on the track and reused for later rides there.
3. **Line detection on a new track:** find the point the rider passes most often in the same direction (radius 8 m, heading ±45°, passes ≥ 30 s apart). Prefer high-speed straights. Place the line perpendicular to the heading there.
4. **Laps:** a crossing in the right direction closes a lap. The out-lap, the in-lap, pit stops (stopped > 20 s) and off-loop laps are flagged `partial` and excluded from best laps and stats. A gap of more than 60 s off-track splits the session into **motos**.
5. **Override:** you can still drag the line on the map. All rides on that track are then recomputed. This is optional and never required.

## Views (phone first)
- **Day / ride list**, grouped by date, with rider chips and a multi-select for rider assignment.
- **Ride:** a lap table (time, Δ to best, partial flag), best lap, **theoretical best** (from 4 auto-split equal-length segments), the map with the selected lap coloured by speed, and the motos.
- **Rider:** history per track, PB per track, and a consistency line (std-dev of complete laps per ride).

## Acceptance checks
Golden set: **≥ 10 real rides** from our own Garmin (MX) and RaceBox Mini S, including **≥ 2 from the local track that start in the parking lot and join/leave mid-loop**, each with reference lap times from a manually set start/finish line (another lap-timer app or a stopwatch) (`tests/golden/`).
1. Lap **count** matches the reference on ≥ 9/10 golden rides, with no manual input.
2. Lap **time**: within **±1.0 s** for Garmin (1 Hz) and **±0.2 s** for RaceBox (25 Hz) per complete lap, on rides where the counts match.
3. A second ride at the same track reuses the stored line, and the per-lap line position doesn't change between rides.
4. Re-importing the same activity or file creates **no duplicate** (dedupe on source id or file hash).
5. Failure states: a corrupt or empty file gives a readable error and stores nothing. A ride with < 2 laps is stored as "no laps detected" with its map. An expired Garmin token shows a banner "Reconnect Garmin", and FIT upload still works.
6. Partial states: a Garmin sync interrupted mid-run resumes without duplicating or losing rides.
7. Rider reassignment across 5 selected rides updates the lists and PBs everywhere in one action. Repeating it is a no-op.
8. Lap-level: on one Garmin ride, assigning 2 laps (or one moto) to a kid moves exactly those laps into the kid's history and PB and out of the owner's; the ride shows both rider chips. Repeating it is a no-op. A later whole-ride assignment overrides it for all laps.
9. Track zone: on the parking-lot golden rides, the trimmed out-lap and in-lap are flagged partial and no off-track time ends up in a complete lap. Rides below the confidence threshold ask for confirmation; after one confirm, the next ride on that track needs none.
10. Activities: a Garmin cycling or running activity syncs with its type; a running-track ride gets laps; a road run is stored with its map as "no laps detected" and never touches MX stats or PBs.
11. The Flutter web build installs on iPhone (Safari) and Android (Chrome). The ride view is usable at 375 px width with gloves-off taps (targets ≥ 44 px).
12. Security: HTTPS only. The Garmin token is encrypted at rest with a key that isn't in the repo. There's no public signup. The security review (`tlb-security-review`) passes before the first deploy.

## Stop / rethink if
- Auto-detection misses check 1 on more than 2 of 10 golden rides after the algorithm bead. Then rethink before building the UI on top of it.
- The Rust Garmin login takes more than ~2 days to get working (MFA included), or breaks repeatedly. Then ship FIT upload only in slice 1 and decide: Python `garth` sidecar, or apply for the official Garmin API. This is a decision for you.
- The track-zone confidence asks for confirmation on more than half of the golden rides. Then rethink the trimming rule before building the UI.

## Sign-off (full track)
Only you: you own the data and the Garmin account, and you're the kids' guardian. There's a ToS risk with the unofficial Garmin access: accepted by you on 2026-12-15 (D-5).
