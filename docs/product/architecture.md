# Architecture

_Living doc: the structure as built, updated at every slice fold-back. Decisions: ADR 002 (Flutter + Rust + SQLite)._

## Shape
- `backend/crates/pipeline`: pure Rust, no IO. `parse` (FIT via fitparser, tolerant RaceBox CSV) → cleaned points → `analyze::process(points, activity, known_tracks)`.
- `backend/crates/api`: axum HTTP API + CLI (`track-timer`), SQLite (WAL, synchronous=FULL) and a write-once raw store. Contract: `docs/sdlc/01-core-loop/api.md`.
- `app/`: Flutter, web build served by the Rust binary (same origin, cookie session). Native builds later (slice 02+).

## The pipeline (deterministic, no LLM)
1. **Gate detection** (new tracks): candidate gates every ~8 m along the trace, perpendicular to the riding direction; the whole trace is intersected with each (segment grid index). Winner = most lap-like crossing intervals, tie-break fast + straight. Crossings must pass through within ±60° of the riding direction and look like the other passes 25 m before/after (filters a walk-in from the parking lot that crosses the line). The stored gate is widened to track width + GPS margin (default 20 m) unless that picks up a neighbouring lane.
2. **Reference lap** = lap-like interval closest to the median → its polyline defines the loop corridor (15 m MX).
3. **Breaks** (standing / off-loop / recording gap > 60 s) split **motos**. Per moto: **out-lap** from zone entry (first on-loop point before the first crossing) and **in-lap** to zone exit.
4. **Partial laps**: pit stop (> 20 s standing), off-loop (> 5 s), too slow (> 1.5× median), too fast (< 0.7× median).
5. **Sectors**: split gates at 25/50/75 % of the reference lap → theoretical best.
6. **Confidence** = 0.4·laps + 0.3·consistency + 0.3·time on loop. Below 0.7 on an unconfirmed track → ask once.
7. **Track matching**: venue by distance (1.5 km); candidate tracks run with their stored gate; match if the loop shapes are within mean 5 m / p95 15 m / length ±5 %. Otherwise a new track at that venue.

## Data safety
- Raw files: SHA-256 named, temp → fsync → verify → rename → fsync dir; never rewritten (a damaged file is reported, never overwritten).
- Import = raw file first (idempotent), then raw row + ride + laps in **one transaction**. Crash tests kill the real binary at both points.
- Derived data (laps, ride stats, map points) is rebuildable: `track-timer rebuild`. User choices (riders, per-lap assignments as **time ranges**, track labels/gates/confirmations, activity overrides) survive recomputes.
- Integrity: `PRAGMA integrity_check` + re-hash of every raw file at start and daily; problems show in `/api/health`.
- Backups: `VACUUM INTO` before migrations; daily verified backup folders.
