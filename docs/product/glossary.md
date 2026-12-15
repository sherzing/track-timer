# Glossary

_Domain terms, one line each._

- **Ride:** one imported recording (a Garmin activity or a RaceBox session), with a default rider. Single laps can belong to another rider.
- **Rider:** the person on the bike. It isn't a login user. Riders are managed by the family account.
- **Source:** where a ride came from: `garmin-sync`, `fit-upload` or `racebox-file`.
- **Venue:** a place where tracks are ridden (a geofence), e.g. DMX or MX Ride. It holds one or more tracks.
- **Track:** one layout at a venue, detected once from a session and stored, with its shape, start/finish line, confirmed entry/exit and a label (e.g. *DMX season 26/27*). Lap times compare only within one track.
- **Track type:** what the track is: circuit, motocross, supercross, enduro/desert, running track, pump track, other. Independent of the kind.
- **Raw file:** a source file stored byte-for-byte, write-once, with its SHA-256. All other data is derived from it and can be rebuilt.
- **Gate:** the stored start/finish line as a segment across the track width plus a GPS-error margin; a lap closes wherever the rider crosses it.
- **Track kind:** `permanent` (a circuit), `season` (relaid about yearly) or `one-off` (a desert race). Used to sort and archive, not to match.
- **Watch wearer:** who currently wears the Garmin watch. New synced rides default to them.
- **Start/finish line:** a segment perpendicular to the riding direction. Crossing it in the right direction closes a lap. It's auto-detected.
- **Lap:** the time between two line crossings. `complete` or `partial` (out-lap, in-lap, pit stop, off-loop). Belongs to exactly one rider.
- **Moto:** a block of laps without a break longer than 60 s.
- **Theoretical best:** the sum of the best times for each of the lap's auto-split segments.
- **Golden ride:** a real ride with reference lap times from a manually set line, used as the acceptance fixture.
- **Activity type:** the sport of a ride (motocross, cycling, mtb, running, …). It selects the lap-engine thresholds (the activity profile).
- **Track zone:** the part of a ride's trace on the track loop (passed ≥ 3 times). The parking lot and access road before and after it are trimmed off as off-track.
- **Confidence:** a 0–1 score for how cleanly the track zone was found. Below the threshold, the app asks for one tap to confirm the entry/exit, and the track remembers the answer.
