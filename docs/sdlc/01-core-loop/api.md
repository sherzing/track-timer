status: slice 01 contract (backend `backend/crates/api` implements it, Flutter `app/` consumes it)

# API contract — slice 01

JSON over HTTP, same origin as the web app (the Rust binary serves `app/build/web` at `/`).
Auth: a session cookie `tt_session` (HttpOnly, SameSite=Lax) from `POST /api/login`. Every `/api/*` call
except `login` and `health` returns `401 {"error":"unauthorized"}` without it.
Errors: non-2xx with `{"error": "<machine code>", "message": "<readable text>"}`.
Times: RFC 3339 UTC strings (`started_at`); offsets inside a ride are seconds (`f64`) from the ride start.
IDs: integers. Durations: seconds (`f64`). Distances: metres. Speeds: m/s.

## Types
```jsonc
Rider      { "id": 1, "name": "Kid A", "color": "#E4572E", "bike": "KX85" /*nullable*/ }
RiderChip  { "id": 1, "name": "Kid A", "color": "#E4572E" }
LatLon     { "lat": 25.0, "lon": 55.0 }
Gate       { "a": LatLon, "b": LatLon }          // segment; laps close when crossed in the riding direction
Track      { "id": 3, "venue_id": 2, "venue_name": "DMX", "label": "DMX season 26/27",
             "type": "motocross" /* circuit|motocross|supercross|enduro_desert|running_track|pump_track|other */,
             "kind": "season"    /* permanent|season|one_off */,
             "length_m": 1650.0, "gate": Gate, "zone_confirmed": true,
             "ride_count": 12, "first_ride": "2026-11-01T08:00:00Z", "last_ride": "..." }
RideSummary{ "id": 7, "started_at": "...", "source": "fit_upload" /*|racebox_file*/, "activity_type": "motocross",
             "duration_s": 3600.0, "distance_m": 21000.0,
             "track": { "id": 3, "label": "DMX season 26/27", "type": "motocross" } /*nullable*/,
             "status": "laps" /*|no_laps*/, "lap_count": 14 /*complete laps*/, "best_lap_s": 95.2 /*nullable*/,
             "riders": [RiderChip],          // every rider with laps in the ride, default rider first
             "default_rider": RiderChip /*null while no rider exists*/, "needs_confirm": false }
Lap        { "idx": 3, "moto": 1, "start_s": 400.1, "end_s": 495.3, "duration_s": 95.2,
             "kind": "complete" /*|out|in|partial*/, "reason": null /*|"pit_stop"|"off_loop"|"too_slow"|"too_fast"*/,
             "rider": RiderChip /*null when the ride has none*/, "delta_to_best_s": 0.0 /*null unless complete*/,
             "sectors_s": [22.1, 25.0, 24.3, 23.8] /*null if a split gate was missed*/ }
Point      [t_s, lat, lon, speed_mps]       // compact array, map-ready, downsampled to ≤ 3000 per ride
RideDetail RideSummary + {
             "laps": [Lap], "motos": [{ "moto": 1, "start_s": 0, "end_s": 900 }],
             "best_lap": Lap /*nullable*/, "theoretical_best_s": 93.8 /*nullable*/,
             "confidence": 0.82, "zone": { "entry_s": 120.0, "exit_s": 3400.0 } /*nullable*/,
             "gate": Gate /*nullable*/, "points": [Point] }
```

## Endpoints
| Method + path | Body | Returns |
|---|---|---|
| `GET /api/health` | – | `{"ok":true,"integrity":"ok"|"problem","integrity_message":null}` (no auth) |
| `POST /api/login` | `{"password":"…"}` | `204` + cookie, or `401` |
| `POST /api/logout` | – | `204` |
| `GET /api/riders` | – | `[Rider]` |
| `POST /api/riders` | `{"name","color","bike"?}` | `Rider` |
| `PATCH /api/riders/{id}` | any of `name,color,bike` | `Rider` |
| `GET /api/settings` | – | `{"watch_wearer": RiderChip|null, "owner": RiderChip|null}` |
| `PUT /api/settings` | `{"watch_wearer_id"?: int, "owner_id"?: int}` | same as GET |
| `POST /api/uploads` | `multipart/form-data`, one or more `file` parts (.fit, RaceBox .csv) | `[{"filename","status":"imported"|"duplicate"|"error","ride_id":int|null,"message":str|null}]` (always 200; per-file status) |
| `GET /api/rides?from=YYYY-MM-DD&to=YYYY-MM-DD` | – | `[RideSummary]` newest first (both params optional) |
| `GET /api/rides/{id}` | – | `RideDetail` |
| `PATCH /api/rides/{id}` | `{"activity_type": "…"}` | `RideDetail` (recomputed with that activity profile) |
| `POST /api/rides/assign` | `{"ride_ids":[…], "rider_id": n}` | `[RideSummary]` — whole rides: default rider + every lap. Idempotent. |
| `POST /api/rides/{id}/assign-laps` | `{"lap_idxs":[…] }` or `{"moto": n}`, plus `"rider_id": n` | `RideDetail`. Idempotent. Survives recomputes (stored as time ranges). |
| `POST /api/rides/{id}/confirm-zone` | `{"entry_s": f, "exit_s": f}` (send the proposed values to accept them) | `RideDetail`; stores entry/exit on the track, `zone_confirmed=true` |
| `DELETE /api/rides/{id}` | – | `204` (moves to trash) |
| `GET /api/trash` | – | `[RideSummary]` |
| `POST /api/trash/{id}/restore` | – | `RideSummary` |
| `POST /api/trash/empty` | `{"confirm": true}` | `{"deleted": n}` (deletes rides and their raw files for good) |
| `GET /api/tracks` | – | `[Track]` |
| `PATCH /api/tracks/{id}` | any of `label,type,kind` | `Track` |
| `PUT /api/tracks/{id}/gate` | `Gate` | `Track`; every ride on the track is recomputed |
| `PATCH /api/venues/{id}` | `{"name": "DMX"}` | `204` |
| `GET /api/riders/{id}/history` | – | `{"rider": Rider, "tracks": [{"track": Track, "pb_s": f|null, "pb_ride_id": int|null, "rides": [{"ride_id","started_at","best_s","complete_laps","stddev_s"}]}]}` — tracks grouped by venue, newest venue activity first |

## Behaviour notes for the UI
- `needs_confirm=true` → the ride view shows the proposed entry/exit (`zone`) on the map with "Looks right" / "Fix" (drag entry/exit along the trace, then `confirm-zone`).
- Lap rows with `kind != complete` are greyed and never count toward best/PB.
- Rider colours are the chip colours everywhere.
