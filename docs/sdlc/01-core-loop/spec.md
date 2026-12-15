status: draft — backs intent.md (01 core loop)

# Spec — 01 core loop

## Shape
- **One web app, installable as a PWA** on iPhone and Android, plus the same app on desktop. There's no native app.
- **Python API (FastAPI) + Postgres** on a public cloud host, behind HTTPS and one family login.
- Deterministic pipeline, no LLM: `ingest → normalise points → match/create track → start/finish → laps → stats`.

## Ingest
| Source | Path in slice 1 | Notes |
|---|---|---|
| Garmin (motocross activity) | **Auto-sync** through Garmin Connect (unofficial, `garth`-style OAuth). The user logs in once in the app, MFA included. The server keeps **only the encrypted refresh token**, never the password. | Polls for new activities of type motocross (and other GPS activities on opt-in). |
| Garmin fallback | Upload a `.fit` file | Same parser. Used for test fixtures and for when sync is broken. |
| RaceBox Mini S | Upload the CSV exported from the RaceBox app/cloud (VBO/GPX if CSV is unavailable) | Mini S records standalone. Live BLE / Android Web Bluetooth is a later slice. |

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
2. **Line detection on a new track:** find the point the rider passes most often in the same direction (radius 8 m, heading ±45°, passes ≥ 30 s apart). Prefer high-speed straights. Place the line perpendicular to the heading there.
3. **Laps:** a crossing in the right direction closes a lap. The out-lap, the in-lap, pit stops (stopped > 20 s) and off-loop laps are flagged `partial` and excluded from best laps and stats. A gap of more than 60 s off-track splits the session into **motos**.
4. **Override:** you can still drag the line on the map. All rides on that track are then recomputed. This is optional and never required.

## Views (phone first)
- **Day / ride list**, grouped by date, with rider chips and a multi-select for rider assignment.
- **Ride:** a lap table (time, Δ to best, partial flag), best lap, **theoretical best** (from 4 auto-split equal-length segments), the map with the selected lap coloured by speed, and the motos.
- **Rider:** history per track, PB per track, and a consistency line (std-dev of complete laps per ride).

## Acceptance checks
Golden set: **≥ 10 real rides** from our own Garmin (MX) and RaceBox Mini S, each with reference lap times from a manually set start/finish line (another lap-timer app or a stopwatch) (`tests/golden/`).
1. Lap **count** matches the reference on ≥ 9/10 golden rides, with no manual input.
2. Lap **time**: within **±1.0 s** for Garmin (1 Hz) and **±0.2 s** for RaceBox (25 Hz) per complete lap, on rides where the counts match.
3. A second ride at the same track reuses the stored line, and the per-lap line position doesn't change between rides.
4. Re-importing the same activity or file creates **no duplicate** (dedupe on source id or file hash).
5. Failure states: a corrupt or empty file gives a readable error and stores nothing. A ride with < 2 laps is stored as "no laps detected" with its map. An expired Garmin token shows a banner "Reconnect Garmin", and FIT upload still works.
6. Partial states: a Garmin sync interrupted mid-run resumes without duplicating or losing rides.
7. Rider reassignment across 5 selected rides updates the lists and PBs everywhere in one action. Repeating it is a no-op.
7b. Lap-level: on one Garmin ride, assigning 2 laps (or one moto) to a kid moves exactly those laps into the kid's history and PB and out of the owner's; the ride shows both rider chips. Repeating it is a no-op. A later whole-ride assignment overrides it for all laps.
8. The PWA installs on iPhone (Safari) and Android (Chrome). The ride view is usable at 375 px width with gloves-off taps (targets ≥ 44 px).
9. Security: HTTPS only. The Garmin token is encrypted at rest with a key that isn't in the repo. There's no public signup. The security review (`tlb-security-review`) passes before the first deploy.

## Stop / rethink if
- Auto-detection misses check 1 on more than 2 of 10 golden rides after the algorithm bead. Then rethink before building the UI on top of it.
- Garmin sync breaks repeatedly. Then fall back to FIT upload plus the official API application. This is a decision for you.

## Sign-off (full track)
Only you: you own the data and the Garmin account, and you're the kids' guardian. There's a ToS risk with the unofficial Garmin access: accepted by you on 2026-12-15 (D-5).
