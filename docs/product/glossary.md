# Glossary

_Domain terms, one line each._

- **Ride:** one imported recording (a Garmin activity or a RaceBox session), with a default rider. Single laps can belong to another rider.
- **Rider:** the person on the bike. It isn't a login user. Riders are managed by the family account.
- **Source:** where a ride came from: `garmin-sync`, `fit-upload` or `racebox-file`.
- **Track:** a known riding area (a geofence) with one stored start/finish line.
- **Start/finish line:** a segment perpendicular to the riding direction. Crossing it in the right direction closes a lap. It's auto-detected.
- **Lap:** the time between two line crossings. `complete` or `partial` (out-lap, in-lap, pit stop, off-loop). Belongs to exactly one rider.
- **Moto:** a block of laps without a break longer than 60 s.
- **Theoretical best:** the sum of the best times for each of the lap's auto-split segments.
- **Golden ride:** a real ride with reference lap times from a manually set line, used as the acceptance fixture.
