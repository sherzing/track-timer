status: draft — awaiting your accept (frozen once accepted)
track: full (cloud-hosted, holds a Garmin session token and children's location data)

# Intent — track-timer, slice 01 core loop

## Problem
Existing GPS lap-timer apps for motocross have two problems for us:
1. Start/finish has to be set by hand in the app. It's tedious, and a misplaced line gives misleading lap times.
2. The Garmin **motocross** activity doesn't work with it out of the box.

The kids ride too. Their bikes get a RaceBox Mini S that moves between bikes and riders, so a ride's data
isn't tied to a fixed person. The Garmin watch moves too: a kid can wear it, or a parent rides
behind a kid for a lap or two to time them, so even laps inside one ride can belong to different people.

## Outcome
After a day at the track, every ride (the Garmin rides of whoever wears the watch, and the kids' RaceBox rides) shows up in one
app on the phone and on the web. Each ride has correct lap times with **no manual start/finish setup**,
and the right rider is attached to every lap. The rider can be changed for one or many rides at once,
or for just some laps of a ride (the laps ridden behind a kid go to the kid).

## Not the goal (this slice)
Everything beyond the core loop: sectors, corner/airtime/gate-drop analysis, leaderboards, social
sharing, coach multi-device mode, live Bluetooth. These come later as separate slices.

## How it's judged
Concrete checks are in `spec.md`.
