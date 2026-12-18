// Models for the slice 01 API contract (docs/sdlc/01-core-loop/api.md).
// Every type has fromJson and toJson; toJson(fromJson(x)) == x for contract samples.

import 'dart:ui' show Color;

double _d(Object? v) => (v as num).toDouble();
double? _dn(Object? v) => v == null ? null : (v as num).toDouble();
DateTime _t(Object? v) => DateTime.parse(v as String);
DateTime? _tn(Object? v) => v == null ? null : DateTime.parse(v as String);
String _ts(DateTime t) => t.toUtc().toIso8601String().replaceFirst('.000Z', 'Z');

Color parseHexColor(String hex) {
  var h = hex.replaceFirst('#', '');
  if (h.length == 6) h = 'FF$h';
  return Color(int.tryParse(h, radix: 16) ?? 0xFF888888);
}

const activityTypes = <String>[
  'motocross',
  'cycling',
  'mtb',
  'running',
  'walking',
  'other',
];

const trackTypes = <String>[
  'circuit',
  'motocross',
  'supercross',
  'enduro_desert',
  'running_track',
  'pump_track',
  'other',
];

const trackKinds = <String>['permanent', 'season', 'one_off'];

String humanize(String s) => s.replaceAll('_', ' ');

class RiderChip {
  final int id;
  final String name;
  final String color;
  const RiderChip({required this.id, required this.name, required this.color});

  Color get colour => parseHexColor(color);

  factory RiderChip.fromJson(Map<String, dynamic> j) =>
      RiderChip(id: j['id'] as int, name: j['name'] as String, color: j['color'] as String);
  static RiderChip? fromJsonN(Object? j) =>
      j == null ? null : RiderChip.fromJson(j as Map<String, dynamic>);
  Map<String, dynamic> toJson() => {'id': id, 'name': name, 'color': color};

  @override
  bool operator ==(Object other) => other is RiderChip && other.id == id;
  @override
  int get hashCode => id.hashCode;
}

class Rider {
  final int id;
  final String name;
  final String color;
  final String? bike;
  const Rider({required this.id, required this.name, required this.color, this.bike});

  Color get colour => parseHexColor(color);
  RiderChip get chip => RiderChip(id: id, name: name, color: color);

  factory Rider.fromJson(Map<String, dynamic> j) => Rider(
        id: j['id'] as int,
        name: j['name'] as String,
        color: j['color'] as String,
        bike: j['bike'] as String?,
      );
  Map<String, dynamic> toJson() => {'id': id, 'name': name, 'color': color, 'bike': bike};
}

class LatLon {
  final double lat;
  final double lon;
  const LatLon(this.lat, this.lon);
  factory LatLon.fromJson(Map<String, dynamic> j) => LatLon(_d(j['lat']), _d(j['lon']));
  Map<String, dynamic> toJson() => {'lat': lat, 'lon': lon};
}

class Gate {
  final LatLon a;
  final LatLon b;
  const Gate(this.a, this.b);
  factory Gate.fromJson(Map<String, dynamic> j) => Gate(
        LatLon.fromJson(j['a'] as Map<String, dynamic>),
        LatLon.fromJson(j['b'] as Map<String, dynamic>),
      );
  static Gate? fromJsonN(Object? j) => j == null ? null : Gate.fromJson(j as Map<String, dynamic>);
  Map<String, dynamic> toJson() => {'a': a.toJson(), 'b': b.toJson()};
}

class Track {
  final int id;
  final int venueId;
  final String venueName;
  final String label;
  final String type;
  final String kind;
  final double lengthM;
  final Gate? gate;
  final bool zoneConfirmed;
  final int rideCount;
  final DateTime? firstRide;
  final DateTime? lastRide;

  const Track({
    required this.id,
    required this.venueId,
    required this.venueName,
    required this.label,
    required this.type,
    required this.kind,
    required this.lengthM,
    required this.gate,
    required this.zoneConfirmed,
    required this.rideCount,
    required this.firstRide,
    required this.lastRide,
  });

  Track copyWith({String? label, String? type, String? kind, Gate? gate, int? rideCount}) => Track(
        id: id,
        venueId: venueId,
        venueName: venueName,
        label: label ?? this.label,
        type: type ?? this.type,
        kind: kind ?? this.kind,
        lengthM: lengthM,
        gate: gate ?? this.gate,
        zoneConfirmed: zoneConfirmed,
        rideCount: rideCount ?? this.rideCount,
        firstRide: firstRide,
        lastRide: lastRide,
      );

  factory Track.fromJson(Map<String, dynamic> j) => Track(
        id: j['id'] as int,
        venueId: j['venue_id'] as int,
        venueName: j['venue_name'] as String,
        label: j['label'] as String,
        type: j['type'] as String,
        kind: j['kind'] as String,
        lengthM: _d(j['length_m']),
        gate: Gate.fromJsonN(j['gate']),
        zoneConfirmed: j['zone_confirmed'] as bool,
        rideCount: j['ride_count'] as int,
        firstRide: _tn(j['first_ride']),
        lastRide: _tn(j['last_ride']),
      );
  Map<String, dynamic> toJson() => {
        'id': id,
        'venue_id': venueId,
        'venue_name': venueName,
        'label': label,
        'type': type,
        'kind': kind,
        'length_m': lengthM,
        'gate': gate?.toJson(),
        'zone_confirmed': zoneConfirmed,
        'ride_count': rideCount,
        'first_ride': firstRide == null ? null : _ts(firstRide!),
        'last_ride': lastRide == null ? null : _ts(lastRide!),
      };
}

class TrackRef {
  final int id;
  final String label;
  final String type;
  const TrackRef({required this.id, required this.label, required this.type});
  factory TrackRef.fromJson(Map<String, dynamic> j) =>
      TrackRef(id: j['id'] as int, label: j['label'] as String, type: j['type'] as String);
  static TrackRef? fromJsonN(Object? j) =>
      j == null ? null : TrackRef.fromJson(j as Map<String, dynamic>);
  Map<String, dynamic> toJson() => {'id': id, 'label': label, 'type': type};
}

class RideSummary {
  final int id;
  final DateTime startedAt;
  final String source;
  final String activityType;
  final double durationS;
  final double distanceM;
  final TrackRef? track;
  final String status;
  final int lapCount;
  final double? bestLapS;
  final List<RiderChip> riders;
  /// Null until a rider exists for this ride (e.g. imported before any rider was added).
  final RiderChip? defaultRider;
  final bool needsConfirm;

  const RideSummary({
    required this.id,
    required this.startedAt,
    required this.source,
    required this.activityType,
    required this.durationS,
    required this.distanceM,
    required this.track,
    required this.status,
    required this.lapCount,
    required this.bestLapS,
    required this.riders,
    required this.defaultRider,
    required this.needsConfirm,
  });

  bool get hasLaps => status == 'laps';

  factory RideSummary.fromJson(Map<String, dynamic> j) => RideSummary(
        id: j['id'] as int,
        startedAt: _t(j['started_at']),
        source: j['source'] as String,
        activityType: j['activity_type'] as String,
        durationS: _d(j['duration_s']),
        distanceM: _d(j['distance_m']),
        track: TrackRef.fromJsonN(j['track']),
        status: j['status'] as String,
        lapCount: j['lap_count'] as int,
        bestLapS: _dn(j['best_lap_s']),
        riders: [
          for (final r in j['riders'] as List) RiderChip.fromJson(r as Map<String, dynamic>),
        ],
        defaultRider: RiderChip.fromJsonN(j['default_rider']),
        needsConfirm: j['needs_confirm'] as bool,
      );

  Map<String, dynamic> toJson() => {
        'id': id,
        'started_at': _ts(startedAt),
        'source': source,
        'activity_type': activityType,
        'duration_s': durationS,
        'distance_m': distanceM,
        'track': track?.toJson(),
        'status': status,
        'lap_count': lapCount,
        'best_lap_s': bestLapS,
        'riders': [for (final r in riders) r.toJson()],
        'default_rider': defaultRider?.toJson(),
        'needs_confirm': needsConfirm,
      };
}

class Lap {
  final int idx;
  final int moto;
  final double startS;
  final double endS;
  final double durationS;
  final String kind;
  final String? reason;
  /// Null when neither the lap nor its ride has a rider yet.
  final RiderChip? rider;
  final double? deltaToBestS;
  final List<double>? sectorsS;

  const Lap({
    required this.idx,
    required this.moto,
    required this.startS,
    required this.endS,
    required this.durationS,
    required this.kind,
    required this.reason,
    required this.rider,
    required this.deltaToBestS,
    required this.sectorsS,
  });

  bool get isComplete => kind == 'complete';

  /// Readable reason for a greyed lap, e.g. "out lap" or "partial · pit stop".
  String get kindLabel {
    final base = switch (kind) {
      'out' => 'out lap',
      'in' => 'in lap',
      'partial' => 'partial',
      _ => kind,
    };
    return reason == null ? base : '$base · ${humanize(reason!)}';
  }

  Lap withRider(RiderChip r) => Lap(
        idx: idx,
        moto: moto,
        startS: startS,
        endS: endS,
        durationS: durationS,
        kind: kind,
        reason: reason,
        rider: r,
        deltaToBestS: deltaToBestS,
        sectorsS: sectorsS,
      );

  factory Lap.fromJson(Map<String, dynamic> j) => Lap(
        idx: j['idx'] as int,
        moto: j['moto'] as int,
        startS: _d(j['start_s']),
        endS: _d(j['end_s']),
        durationS: _d(j['duration_s']),
        kind: j['kind'] as String,
        reason: j['reason'] as String?,
        rider: RiderChip.fromJsonN(j['rider']),
        deltaToBestS: _dn(j['delta_to_best_s']),
        sectorsS: j['sectors_s'] == null
            ? null
            : [for (final s in j['sectors_s'] as List) _d(s)],
      );
  static Lap? fromJsonN(Object? j) => j == null ? null : Lap.fromJson(j as Map<String, dynamic>);

  Map<String, dynamic> toJson() => {
        'idx': idx,
        'moto': moto,
        'start_s': startS,
        'end_s': endS,
        'duration_s': durationS,
        'kind': kind,
        'reason': reason,
        'rider': rider?.toJson(),
        'delta_to_best_s': deltaToBestS,
        'sectors_s': sectorsS,
      };
}

/// One GPS sample: `[t_s, lat, lon, speed_mps]`.
class RidePoint {
  final double t;
  final double lat;
  final double lon;
  final double speed;
  const RidePoint(this.t, this.lat, this.lon, this.speed);
  factory RidePoint.fromJson(List<dynamic> a) => RidePoint(_d(a[0]), _d(a[1]), _d(a[2]), _d(a[3]));
  List<double> toJson() => [t, lat, lon, speed];
}

class Moto {
  final int moto;
  final double startS;
  final double endS;
  const Moto({required this.moto, required this.startS, required this.endS});
  factory Moto.fromJson(Map<String, dynamic> j) =>
      Moto(moto: j['moto'] as int, startS: _d(j['start_s']), endS: _d(j['end_s']));
  Map<String, dynamic> toJson() => {'moto': moto, 'start_s': startS, 'end_s': endS};
}

class Zone {
  final double entryS;
  final double exitS;
  const Zone({required this.entryS, required this.exitS});
  factory Zone.fromJson(Map<String, dynamic> j) =>
      Zone(entryS: _d(j['entry_s']), exitS: _d(j['exit_s']));
  static Zone? fromJsonN(Object? j) => j == null ? null : Zone.fromJson(j as Map<String, dynamic>);
  Map<String, dynamic> toJson() => {'entry_s': entryS, 'exit_s': exitS};
}

class RideDetail {
  final RideSummary summary;
  final List<Lap> laps;
  final List<Moto> motos;
  final Lap? bestLap;
  final double? theoreticalBestS;
  final double confidence;
  final Zone? zone;
  final Gate? gate;
  final List<RidePoint> points;

  const RideDetail({
    required this.summary,
    required this.laps,
    required this.motos,
    required this.bestLap,
    required this.theoreticalBestS,
    required this.confidence,
    required this.zone,
    required this.gate,
    required this.points,
  });

  int get id => summary.id;

  factory RideDetail.fromJson(Map<String, dynamic> j) => RideDetail(
        summary: RideSummary.fromJson(j),
        laps: [for (final l in j['laps'] as List) Lap.fromJson(l as Map<String, dynamic>)],
        motos: [for (final m in j['motos'] as List) Moto.fromJson(m as Map<String, dynamic>)],
        bestLap: Lap.fromJsonN(j['best_lap']),
        theoreticalBestS: _dn(j['theoretical_best_s']),
        confidence: _d(j['confidence']),
        zone: Zone.fromJsonN(j['zone']),
        gate: Gate.fromJsonN(j['gate']),
        points: [for (final p in j['points'] as List) RidePoint.fromJson(p as List)],
      );

  Map<String, dynamic> toJson() => {
        ...summary.toJson(),
        'laps': [for (final l in laps) l.toJson()],
        'motos': [for (final m in motos) m.toJson()],
        'best_lap': bestLap?.toJson(),
        'theoretical_best_s': theoreticalBestS,
        'confidence': confidence,
        'zone': zone?.toJson(),
        'gate': gate?.toJson(),
        'points': [for (final p in points) p.toJson()],
      };
}

class Settings {
  final RiderChip? watchWearer;
  final RiderChip? owner;
  const Settings({this.watchWearer, this.owner});
  factory Settings.fromJson(Map<String, dynamic> j) => Settings(
        watchWearer: RiderChip.fromJsonN(j['watch_wearer']),
        owner: RiderChip.fromJsonN(j['owner']),
      );
  Map<String, dynamic> toJson() => {'watch_wearer': watchWearer?.toJson(), 'owner': owner?.toJson()};
}

class Health {
  final bool ok;
  final String integrity;
  final String? integrityMessage;
  const Health({required this.ok, required this.integrity, this.integrityMessage});
  factory Health.fromJson(Map<String, dynamic> j) => Health(
        ok: j['ok'] as bool,
        integrity: j['integrity'] as String,
        integrityMessage: j['integrity_message'] as String?,
      );
}

class UploadResult {
  final String filename;
  final String status; // imported | duplicate | error
  final int? rideId;
  final String? message;
  const UploadResult({required this.filename, required this.status, this.rideId, this.message});
  factory UploadResult.fromJson(Map<String, dynamic> j) => UploadResult(
        filename: j['filename'] as String,
        status: j['status'] as String,
        rideId: j['ride_id'] as int?,
        message: j['message'] as String?,
      );
  Map<String, dynamic> toJson() =>
      {'filename': filename, 'status': status, 'ride_id': rideId, 'message': message};
}

class HistoryRide {
  final int rideId;
  final DateTime startedAt;
  final double? bestS;
  final int completeLaps;
  final double? stddevS;
  const HistoryRide({
    required this.rideId,
    required this.startedAt,
    required this.bestS,
    required this.completeLaps,
    required this.stddevS,
  });
  factory HistoryRide.fromJson(Map<String, dynamic> j) => HistoryRide(
        rideId: j['ride_id'] as int,
        startedAt: _t(j['started_at']),
        bestS: _dn(j['best_s']),
        completeLaps: j['complete_laps'] as int,
        stddevS: _dn(j['stddev_s']),
      );
  Map<String, dynamic> toJson() => {
        'ride_id': rideId,
        'started_at': _ts(startedAt),
        'best_s': bestS,
        'complete_laps': completeLaps,
        'stddev_s': stddevS,
      };
}

class TrackHistory {
  final Track track;
  final double? pbS;
  final int? pbRideId;
  final List<HistoryRide> rides;
  const TrackHistory({required this.track, this.pbS, this.pbRideId, required this.rides});
  factory TrackHistory.fromJson(Map<String, dynamic> j) => TrackHistory(
        track: Track.fromJson(j['track'] as Map<String, dynamic>),
        pbS: _dn(j['pb_s']),
        pbRideId: j['pb_ride_id'] as int?,
        rides: [for (final r in j['rides'] as List) HistoryRide.fromJson(r as Map<String, dynamic>)],
      );
  Map<String, dynamic> toJson() => {
        'track': track.toJson(),
        'pb_s': pbS,
        'pb_ride_id': pbRideId,
        'rides': [for (final r in rides) r.toJson()],
      };
}

class RiderHistory {
  final Rider rider;
  final List<TrackHistory> tracks;
  const RiderHistory({required this.rider, required this.tracks});
  factory RiderHistory.fromJson(Map<String, dynamic> j) => RiderHistory(
        rider: Rider.fromJson(j['rider'] as Map<String, dynamic>),
        tracks: [for (final t in j['tracks'] as List) TrackHistory.fromJson(t as Map<String, dynamic>)],
      );
  Map<String, dynamic> toJson() => {
        'rider': rider.toJson(),
        'tracks': [for (final t in tracks) t.toJson()],
      };
}

class UploadFile {
  final String name;
  final List<int> bytes;
  const UploadFile(this.name, this.bytes);
}
