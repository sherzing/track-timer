import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:track_timer/api/fake_api.dart';
import 'package:track_timer/api/models.dart';

/// A full RideDetail built from the samples in docs/sdlc/01-core-loop/api.md.
const rideDetailJson = '''
{
  "id": 7, "started_at": "2026-11-01T08:00:00Z", "source": "fit_upload", "activity_type": "motocross",
  "duration_s": 3600.0, "distance_m": 21000.0,
  "track": { "id": 3, "label": "DMX season 26/27", "type": "motocross" },
  "status": "laps", "lap_count": 14, "best_lap_s": 95.2,
  "riders": [{ "id": 1, "name": "Kid A", "color": "#E4572E" }, { "id": 2, "name": "Dad", "color": "#2E86DE" }],
  "default_rider": { "id": 1, "name": "Kid A", "color": "#E4572E" },
  "needs_confirm": false,
  "laps": [
    { "idx": 3, "moto": 1, "start_s": 400.1, "end_s": 495.3, "duration_s": 95.2,
      "kind": "complete", "reason": null,
      "rider": { "id": 1, "name": "Kid A", "color": "#E4572E" }, "delta_to_best_s": 0.0,
      "sectors_s": [22.1, 25.0, 24.3, 23.8] },
    { "idx": 4, "moto": 1, "start_s": 495.3, "end_s": 640.0, "duration_s": 144.7,
      "kind": "partial", "reason": "pit_stop",
      "rider": { "id": 2, "name": "Dad", "color": "#2E86DE" }, "delta_to_best_s": null,
      "sectors_s": null }
  ],
  "motos": [{ "moto": 1, "start_s": 0, "end_s": 900 }],
  "best_lap": { "idx": 3, "moto": 1, "start_s": 400.1, "end_s": 495.3, "duration_s": 95.2,
      "kind": "complete", "reason": null,
      "rider": { "id": 1, "name": "Kid A", "color": "#E4572E" }, "delta_to_best_s": 0.0,
      "sectors_s": [22.1, 25.0, 24.3, 23.8] },
  "theoretical_best_s": 93.8,
  "confidence": 0.82,
  "zone": { "entry_s": 120.0, "exit_s": 3400.0 },
  "gate": { "a": { "lat": 25.0, "lon": 55.0 }, "b": { "lat": 25.0001, "lon": 55.0002 } },
  "points": [[0, 25.0, 55.0, 0.0], [1.0, 25.00001, 55.00001, 3.5]]
}
''';

void main() {
  test('RideDetail fromJson round-trips the contract sample', () {
    final j = jsonDecode(rideDetailJson) as Map<String, dynamic>;
    final d = RideDetail.fromJson(j);
    expect(d.summary.id, 7);
    expect(d.summary.startedAt, DateTime.utc(2026, 11, 1, 8));
    expect(d.summary.track!.label, 'DMX season 26/27');
    expect(d.summary.riders.map((r) => r.name), ['Kid A', 'Dad']);
    expect(d.laps, hasLength(2));
    expect(d.laps[1].isComplete, isFalse);
    expect(d.laps[1].kindLabel, 'partial · pit stop');
    expect(d.laps[0].sectorsS, [22.1, 25.0, 24.3, 23.8]);
    expect(d.bestLap!.idx, 3);
    expect(d.motos.single.endS, 900.0);
    expect(d.zone!.entryS, 120.0);
    expect(d.gate!.b.lon, 55.0002);
    expect(d.points[1].speed, 3.5);
    expect(d.toJson(), equals(j));
  });

  test('nullable fields round-trip as null', () {
    final j = jsonDecode(rideDetailJson) as Map<String, dynamic>;
    j['track'] = null;
    j['best_lap_s'] = null;
    j['best_lap'] = null;
    j['theoretical_best_s'] = null;
    j['zone'] = null;
    j['gate'] = null;
    j['status'] = 'no_laps';
    j['laps'] = [];
    j['motos'] = [];
    final d = RideDetail.fromJson(j);
    expect(d.summary.hasLaps, isFalse);
    expect(d.toJson(), equals(j));
  });

  test('Track, RiderHistory, Settings, UploadResult round-trip', () {
    final track = {
      'id': 3, 'venue_id': 2, 'venue_name': 'DMX', 'label': 'DMX season 26/27', 'type': 'motocross',
      'kind': 'season', 'length_m': 1650.0,
      'gate': {'a': {'lat': 25.0, 'lon': 55.0}, 'b': {'lat': 25.0, 'lon': 55.0002}},
      'zone_confirmed': true, 'ride_count': 12,
      'first_ride': '2026-11-01T08:00:00Z', 'last_ride': '2026-12-01T08:00:00Z',
    };
    expect(Track.fromJson(track).toJson(), equals(track));
    final hist = {
      'rider': {'id': 1, 'name': 'Kid A', 'color': '#E4572E', 'bike': null},
      'tracks': [
        {
          'track': track, 'pb_s': 95.2, 'pb_ride_id': 7,
          'rides': [
            {'ride_id': 7, 'started_at': '2026-11-01T08:00:00Z', 'best_s': 95.2, 'complete_laps': 12, 'stddev_s': 1.4},
          ],
        },
      ],
    };
    expect(RiderHistory.fromJson(hist).toJson(), equals(hist));
    final settings = {'watch_wearer': {'id': 1, 'name': 'Kid A', 'color': '#E4572E'}, 'owner': null};
    expect(Settings.fromJson(settings).toJson(), equals(settings));
    final up = {'filename': 'a.fit', 'status': 'imported', 'ride_id': 3, 'message': null};
    expect(UploadResult.fromJson(up).toJson(), equals(up));
  });

  test('every FakeApi ride survives a JSON round trip', () async {
    final api = FakeApi();
    for (final s in await api.rides()) {
      final d = await api.ride(s.id);
      final again = RideDetail.fromJson(jsonDecode(jsonEncode(d.toJson())) as Map<String, dynamic>);
      expect(again.toJson(), equals(d.toJson()));
    }
  });

  test('FakeApi data is realistic', () async {
    final api = FakeApi();
    final rides = await api.rides();
    expect(rides.first.startedAt.isAfter(rides.last.startedAt), isTrue);
    final r1 = await api.ride(1);
    expect(r1.motos, hasLength(2));
    expect(r1.summary.riders.map((r) => r.name), containsAll(['Dad', 'Kid A']));
    expect(r1.laps.first.kind, 'out');
    expect(r1.laps.where((l) => l.kind == 'partial'), isNotEmpty);
    for (final l in r1.laps.where((l) => l.isComplete)) {
      expect(l.durationS, inInclusiveRange(60, 200));
      expect(l.sectorsS, hasLength(4));
    }
    expect(r1.theoreticalBestS! <= r1.bestLap!.durationS, isTrue);
    expect(r1.points.length, lessThanOrEqualTo(3000));
    final run = rides.firstWhere((r) => r.activityType == 'running');
    expect(run.status, 'no_laps');
    expect(run.track, isNull);
    expect(rides.where((r) => r.needsConfirm), hasLength(1));
    final h = await api.riderHistory(2);
    expect(h.tracks.first.track.venueName, isNotEmpty);
    expect(h.tracks.any((t) => t.track.label == 'DMX season 25/26'), isTrue);
  });

  test('a ride with no rider yet parses (imported before any rider existed)', () {
    final j = jsonDecode(rideDetailJson) as Map<String, dynamic>;
    j['default_rider'] = null;
    j['riders'] = <dynamic>[];
    for (final l in j['laps'] as List) {
      (l as Map<String, dynamic>)['rider'] = null;
    }
    if (j['best_lap'] != null) (j['best_lap'] as Map<String, dynamic>)['rider'] = null;
    final d = RideDetail.fromJson(j);
    expect(d.summary.defaultRider, isNull);
    expect(d.laps.first.rider, isNull);
    final again = RideDetail.fromJson(jsonDecode(jsonEncode(d.toJson())) as Map<String, dynamic>);
    expect(again.summary.defaultRider, isNull);
  });
}
