import 'dart:math' as math;

import 'api.dart';

/// One recorded call on [FakeApi], for tests.
class FakeCall {
  final String name;
  final Map<String, Object?> args;
  const FakeCall(this.name, this.args);
  @override
  String toString() => '$name($args)';
}

/// In-memory API with synthetic but realistic data: a family of three riders, two venues,
/// motocross rides with motos, out/in laps, a ride that needs zone confirmation and a road run.
/// Used by widget tests and by `--dart-define=FAKE_API=true` demo mode (password: `demo`).
class FakeApi extends Api {
  FakeApi({bool loggedIn = true, this.latency = Duration.zero}) {
    _loggedIn = loggedIn;
    session.value = loggedIn ? true : null;
    _seed();
  }

  final Duration latency;
  final List<FakeCall> calls = [];
  bool _loggedIn = true;

  final Map<int, Rider> _riders = {};
  final Map<int, Track> _tracks = {};
  final Map<int, _FakeRide> _rides = {};
  final Set<int> _trash = {};
  final Set<String> _uploadedNames = {};
  int? _watchWearerId;
  int? _ownerId;
  int _nextRideId = 100;

  Future<void> _tick(String name, [Map<String, Object?> args = const {}]) async {
    calls.add(FakeCall(name, args));
    // Always answer asynchronously, like a real server.
    await Future<void>.microtask(() {});
    if (latency > Duration.zero) await Future<void>.delayed(latency);
    if (!_loggedIn && name != 'login' && name != 'health') {
      session.value = false;
      throw const UnauthorizedException();
    }
  }

  ApiException _notFound(String what) => ApiException(404, 'not_found', '$what not found');

  // ---------------------------------------------------------------- seed data

  void _seed() {
    _riders[1] = const Rider(id: 1, name: 'Dad', color: '#E4572E', bike: 'KTM 350 SX-F');
    _riders[2] = const Rider(id: 2, name: 'Kid A', color: '#2E86DE', bike: 'KX85');
    _riders[3] = const Rider(id: 3, name: 'Kid B', color: '#27AE60', bike: 'TC65');
    _ownerId = 1;
    _watchWearerId = 1;

    final dmx = _Loop(centreLat: 25.0712, centreLon: 55.3104, rx: 180, ry: 90, lobe: 40, wave: 25);
    final dmxOld = _Loop(centreLat: 25.0712, centreLon: 55.3104, rx: 170, ry: 95, lobe: 30, wave: 35);
    final mxr = _Loop(centreLat: 24.9581, centreLon: 55.1802, rx: 90, ry: 45, lobe: 25, wave: 15);
    _loops[1] = dmx;
    _loops[2] = mxr;
    _loops[3] = dmxOld;

    _tracks[1] = Track(
      id: 1, venueId: 1, venueName: 'DMX', label: 'DMX season 26/27', type: 'motocross',
      kind: 'season', lengthM: dmx.length, gate: dmx.gate(), zoneConfirmed: true,
      rideCount: 0, firstRide: null, lastRide: null,
    );
    _tracks[2] = Track(
      id: 2, venueId: 2, venueName: 'MX Ride', label: 'MX Ride supercross 26/27', type: 'supercross',
      kind: 'season', lengthM: mxr.length, gate: mxr.gate(), zoneConfirmed: true,
      rideCount: 0, firstRide: null, lastRide: null,
    );
    _tracks[3] = Track(
      id: 3, venueId: 1, venueName: 'DMX', label: 'DMX season 25/26', type: 'motocross',
      kind: 'season', lengthM: dmxOld.length, gate: dmxOld.gate(), zoneConfirmed: true,
      rideCount: 0, firstRide: null, lastRide: null,
    );

    DateTime d(String s) => DateTime.parse(s);
    _addLapRide(1, d('2026-12-13T06:30:00Z'), 'fit_upload', 1, 1, [6, 5], seed: 1, motoRiders: {2: 2});
    _addLapRide(2, d('2026-12-13T08:10:00Z'), 'racebox_file', 1, 2, [5, 5], seed: 2);
    _addLapRide(3, d('2026-12-13T09:05:00Z'), 'racebox_file', 1, 3, [4], seed: 3);
    _addLapRide(4, d('2026-12-06T07:00:00Z'), 'fit_upload', 1, 1, [7], seed: 4, needsConfirm: true);
    _addRoadRun(5, d('2026-12-06T15:00:00Z'));
    _addLapRide(6, d('2026-11-29T07:30:00Z'), 'racebox_file', 2, 2, [6, 6], seed: 6);
    _addLapRide(7, d('2026-11-22T07:30:00Z'), 'racebox_file', 1, 2, [5, 4], seed: 7);
    _addLapRide(8, d('2026-11-15T07:30:00Z'), 'fit_upload', 1, 1, [6], seed: 8, motoRiders: {});
    _addLapRide(9, d('2026-11-15T08:40:00Z'), 'racebox_file', 1, 2, [5], seed: 9);
    _addLapRide(10, d('2025-12-20T07:30:00Z'), 'racebox_file', 3, 2, [5, 5], seed: 10);
    _addLapRide(11, d('2026-03-14T07:30:00Z'), 'fit_upload', 3, 1, [6], seed: 11);
  }

  final Map<int, _Loop> _loops = {};

  static const _skill = {1: 1.0, 2: 0.86, 3: 0.74};

  void _addLapRide(int id, DateTime start, String source, int trackId, int riderId, List<int> motoLaps,
      {required int seed, Map<int, int> motoRiders = const {}, bool needsConfirm = false}) {
    final loop = _loops[trackId]!;
    final rnd = math.Random(seed);
    final sim = loop.simulate(rnd, motoLaps, (moto) => _skill[motoRiders[moto] ?? riderId]!);
    final chip = _riders[riderId]!.chip;
    final laps = [
      for (final l in sim.laps)
        Lap(
          idx: l.idx, moto: l.moto, startS: l.start, endS: l.end, durationS: _round(l.end - l.start),
          kind: l.kind, reason: l.reason,
          rider: motoRiders[l.moto] != null ? _riders[motoRiders[l.moto]]!.chip : chip,
          deltaToBestS: null, sectorsS: l.sectors,
        ),
    ];
    _rides[id] = _FakeRide(
      id: id, startedAt: start, source: source, activityType: 'motocross', trackId: trackId,
      defaultRider: chip, laps: laps, motos: sim.motos, points: sim.points,
      confidence: needsConfirm ? 0.55 : 0.9 + rnd.nextDouble() * 0.08,
      zone: Zone(entryS: sim.entry, exitS: sim.exit), gate: _tracks[trackId]!.gate,
      needsConfirm: needsConfirm,
    );
  }

  void _addRoadRun(int id, DateTime start) {
    const lat0 = 25.0805, lon0 = 55.1403;
    final pts = <RidePoint>[];
    for (var t = 0; t <= 1800; t += 2) {
      final x = t * 2.9;
      final y = 60 * math.sin(t / 200);
      pts.add(RidePoint(t.toDouble(), lat0 + y / 111320, lon0 + x / (111320 * math.cos(lat0 * math.pi / 180)),
          2.7 + 0.4 * math.sin(t / 37)));
    }
    _rides[id] = _FakeRide(
      id: id, startedAt: start, source: 'fit_upload', activityType: 'running', trackId: null,
      defaultRider: _riders[1]!.chip, laps: [], motos: [], points: pts, confidence: 0,
      zone: null, gate: null, needsConfirm: false,
    );
  }

  // ---------------------------------------------------------------- derived views

  RideDetail _detail(_FakeRide r) {
    final complete = r.laps.where((l) => l.isComplete).toList();
    final best = complete.isEmpty ? null : complete.reduce((a, b) => a.durationS <= b.durationS ? a : b);
    final laps = [
      for (final l in r.laps)
        Lap(
          idx: l.idx, moto: l.moto, startS: l.startS, endS: l.endS, durationS: l.durationS,
          kind: l.kind, reason: l.reason, rider: l.rider,
          deltaToBestS: l.isComplete && best != null ? _round(l.durationS - best.durationS) : null,
          sectorsS: l.sectorsS,
        ),
    ];
    double? theo;
    final withSectors = complete.where((l) => l.sectorsS != null).toList();
    if (withSectors.isNotEmpty) {
      theo = 0;
      for (var i = 0; i < withSectors.first.sectorsS!.length; i++) {
        theo = theo! + withSectors.map((l) => l.sectorsS![i]).reduce(math.min);
      }
      theo = _round(theo!);
    }
    final riders = <RiderChip>[r.defaultRider];
    for (final l in r.laps) {
      if (l.rider != null && !riders.contains(l.rider)) riders.add(l.rider!);
    }
    final track = r.trackId == null ? null : _tracks[r.trackId];
    final summary = RideSummary(
      id: r.id,
      startedAt: r.startedAt,
      source: r.source,
      activityType: r.activityType,
      durationS: r.points.isEmpty ? 0 : r.points.last.t,
      distanceM: _distance(r.points),
      track: track == null ? null : TrackRef(id: track.id, label: track.label, type: track.type),
      status: complete.length >= 2 ? 'laps' : 'no_laps',
      lapCount: complete.length,
      bestLapS: best?.durationS,
      riders: complete.isEmpty ? [r.defaultRider] : riders,
      defaultRider: r.defaultRider,
      needsConfirm: r.needsConfirm,
    );
    return RideDetail(
      summary: summary,
      laps: laps,
      motos: r.motos,
      bestLap: best == null ? null : laps.firstWhere((l) => l.idx == best.idx),
      theoreticalBestS: theo,
      confidence: _round(r.confidence),
      zone: r.zone,
      gate: track?.gate ?? r.gate,
      points: r.points,
    );
  }

  static double _round(double v) => (v * 1000).roundToDouble() / 1000;

  static double _distance(List<RidePoint> pts) {
    var d = 0.0;
    for (var i = 1; i < pts.length; i++) {
      d += _metres(pts[i - 1].lat, pts[i - 1].lon, pts[i].lat, pts[i].lon);
    }
    return d.roundToDouble();
  }

  static double _metres(double lat1, double lon1, double lat2, double lon2) {
    final dy = (lat2 - lat1) * 111320;
    final dx = (lon2 - lon1) * 111320 * math.cos(lat1 * math.pi / 180);
    return math.sqrt(dx * dx + dy * dy);
  }

  Iterable<_FakeRide> get _live => _rides.values.where((r) => !_trash.contains(r.id));

  Track _trackWithStats(Track t) {
    final rides = _live.where((r) => r.trackId == t.id).toList()
      ..sort((a, b) => a.startedAt.compareTo(b.startedAt));
    return Track(
      id: t.id, venueId: t.venueId, venueName: t.venueName, label: t.label, type: t.type,
      kind: t.kind, lengthM: _round(t.lengthM), gate: t.gate, zoneConfirmed: t.zoneConfirmed,
      rideCount: rides.length,
      firstRide: rides.isEmpty ? null : rides.first.startedAt,
      lastRide: rides.isEmpty ? null : rides.last.startedAt,
    );
  }

  _FakeRide _ride(int id) {
    final r = _rides[id];
    if (r == null || _trash.contains(id)) throw _notFound('Ride $id');
    return r;
  }

  Rider _rider(int id) => _riders[id] ?? (throw _notFound('Rider $id'));

  // ---------------------------------------------------------------- Api

  @override
  Future<Health> health() async {
    await _tick('health');
    return const Health(ok: true, integrity: 'ok');
  }

  @override
  Future<void> login(String password) async {
    await _tick('login', {'password': password});
    if (password != 'demo') {
      throw const ApiException(401, 'unauthorized', 'Wrong password.');
    }
    _loggedIn = true;
    session.value = true;
  }

  @override
  Future<void> logout() async {
    await _tick('logout');
    _loggedIn = false;
    session.value = false;
  }

  /// Test helper: the next calls answer 401 as if the session expired.
  void expireSession() => _loggedIn = false;

  @override
  Future<List<Rider>> riders() async {
    await _tick('riders');
    return _riders.values.toList();
  }

  @override
  Future<Rider> createRider({required String name, required String color, String? bike}) async {
    await _tick('createRider', {'name': name, 'color': color, 'bike': bike});
    if (name.trim().isEmpty) throw const ApiException(400, 'invalid', 'Name is required.');
    final id = (_riders.keys.isEmpty ? 0 : _riders.keys.reduce(math.max)) + 1;
    return _riders[id] = Rider(id: id, name: name.trim(), color: color,
        bike: (bike == null || bike.isEmpty) ? null : bike);
  }

  @override
  Future<Rider> updateRider(int id,
      {String? name, String? color, String? bike, bool clearBike = false}) async {
    await _tick('updateRider', {'id': id, 'name': name, 'color': color, 'bike': bike, 'clearBike': clearBike});
    final r = _rider(id);
    final updated = Rider(
      id: id,
      name: name ?? r.name,
      color: color ?? r.color,
      bike: clearBike ? null : (bike ?? r.bike),
    );
    _riders[id] = updated;
    // Chips everywhere follow the rider.
    for (final ride in _rides.values) {
      if (ride.defaultRider.id == id) ride.defaultRider = updated.chip;
      ride.laps = [for (final l in ride.laps) l.rider?.id == id ? l.withRider(updated.chip) : l];
    }
    return updated;
  }

  @override
  Future<Settings> settings() async {
    await _tick('settings');
    return _settings();
  }

  Settings _settings() => Settings(
        watchWearer: _watchWearerId == null ? null : _riders[_watchWearerId]?.chip,
        owner: _ownerId == null ? null : _riders[_ownerId]?.chip,
      );

  @override
  Future<Settings> updateSettings({int? watchWearerId, int? ownerId}) async {
    await _tick('updateSettings', {'watch_wearer_id': watchWearerId, 'owner_id': ownerId});
    if (watchWearerId != null) _watchWearerId = _rider(watchWearerId).id;
    if (ownerId != null) _ownerId = _rider(ownerId).id;
    return _settings();
  }

  @override
  Future<List<UploadResult>> upload(List<UploadFile> files) async {
    await _tick('upload', {'filenames': [for (final f in files) f.name]});
    final out = <UploadResult>[];
    for (final f in files) {
      final lower = f.name.toLowerCase();
      if (!lower.endsWith('.fit') && !lower.endsWith('.csv')) {
        out.add(UploadResult(filename: f.name, status: 'error',
            message: 'Unsupported file type. Upload a Garmin .fit or a RaceBox .csv file.'));
      } else if (f.bytes.isEmpty) {
        out.add(UploadResult(filename: f.name, status: 'error',
            message: 'The file is empty. Nothing was stored.'));
      } else if (_uploadedNames.contains(f.name)) {
        out.add(UploadResult(filename: f.name, status: 'duplicate',
            message: 'Already imported.'));
      } else {
        _uploadedNames.add(f.name);
        final id = _nextRideId++;
        final rider = lower.endsWith('.fit') ? (_watchWearerId ?? 1) : 2;
        _addLapRide(id, DateTime.now().toUtc(), lower.endsWith('.fit') ? 'fit_upload' : 'racebox_file',
            1, rider, [5], seed: id);
        out.add(UploadResult(filename: f.name, status: 'imported', rideId: id));
      }
    }
    return out;
  }

  @override
  Future<List<RideSummary>> rides({DateTime? from, DateTime? to}) async {
    await _tick('rides', {'from': from, 'to': to});
    final list = _live.where((r) {
      final day = DateTime.utc(r.startedAt.year, r.startedAt.month, r.startedAt.day);
      if (from != null && day.isBefore(DateTime.utc(from.year, from.month, from.day))) return false;
      if (to != null && day.isAfter(DateTime.utc(to.year, to.month, to.day))) return false;
      return true;
    }).toList()
      ..sort((a, b) => b.startedAt.compareTo(a.startedAt));
    return [for (final r in list) _detail(r).summary];
  }

  @override
  Future<RideDetail> ride(int id) async {
    await _tick('ride', {'id': id});
    return _detail(_ride(id));
  }

  @override
  Future<RideDetail> setActivityType(int id, String activityType) async {
    await _tick('setActivityType', {'id': id, 'activity_type': activityType});
    final r = _ride(id)..activityType = activityType;
    return _detail(r);
  }

  @override
  Future<List<RideSummary>> assignRides(List<int> rideIds, int riderId) async {
    await _tick('assignRides', {'ride_ids': List<int>.of(rideIds), 'rider_id': riderId});
    final chip = _rider(riderId).chip;
    final out = <RideSummary>[];
    for (final id in rideIds) {
      final r = _ride(id);
      r.defaultRider = chip;
      r.laps = [for (final l in r.laps) l.withRider(chip)];
      out.add(_detail(r).summary);
    }
    return out;
  }

  @override
  Future<RideDetail> assignLaps(int rideId, int riderId, {List<int>? lapIdxs, int? moto}) async {
    await _tick('assignLaps', {'ride_id': rideId, 'rider_id': riderId, 'lap_idxs': lapIdxs, 'moto': moto});
    final chip = _rider(riderId).chip;
    final r = _ride(rideId);
    r.laps = [
      for (final l in r.laps)
        (lapIdxs?.contains(l.idx) ?? false) || (moto != null && l.moto == moto) ? l.withRider(chip) : l,
    ];
    return _detail(r);
  }

  @override
  Future<RideDetail> confirmZone(int rideId, double entryS, double exitS) async {
    await _tick('confirmZone', {'ride_id': rideId, 'entry_s': entryS, 'exit_s': exitS});
    if (exitS <= entryS) throw const ApiException(400, 'invalid', 'Exit must be after entry.');
    final r = _ride(rideId)
      ..zone = Zone(entryS: entryS, exitS: exitS)
      ..needsConfirm = false;
    if (r.trackId != null) {
      final t = _tracks[r.trackId]!;
      _tracks[t.id] = Track(
        id: t.id, venueId: t.venueId, venueName: t.venueName, label: t.label, type: t.type,
        kind: t.kind, lengthM: t.lengthM, gate: t.gate, zoneConfirmed: true,
        rideCount: t.rideCount, firstRide: t.firstRide, lastRide: t.lastRide,
      );
    }
    return _detail(r);
  }

  @override
  Future<void> deleteRide(int id) async {
    await _tick('deleteRide', {'id': id});
    _ride(id);
    _trash.add(id);
  }

  @override
  Future<List<RideSummary>> trash() async {
    await _tick('trash');
    return [for (final id in _trash) _detail(_rides[id]!).summary];
  }

  @override
  Future<RideSummary> restore(int id) async {
    await _tick('restore', {'id': id});
    if (!_trash.remove(id)) throw _notFound('Ride $id in trash');
    return _detail(_rides[id]!).summary;
  }

  @override
  Future<int> emptyTrash() async {
    await _tick('emptyTrash');
    final n = _trash.length;
    for (final id in _trash) {
      _rides.remove(id);
    }
    _trash.clear();
    return n;
  }

  @override
  Future<List<Track>> tracks() async {
    await _tick('tracks');
    return [for (final t in _tracks.values) _trackWithStats(t)];
  }

  @override
  Future<Track> updateTrack(int id, {String? label, String? type, String? kind}) async {
    await _tick('updateTrack', {'id': id, 'label': label, 'type': type, 'kind': kind});
    final t = _tracks[id] ?? (throw _notFound('Track $id'));
    _tracks[id] = t.copyWith(label: label, type: type, kind: kind);
    return _trackWithStats(_tracks[id]!);
  }

  @override
  Future<Track> setGate(int trackId, Gate gate) async {
    await _tick('setGate', {'track_id': trackId, 'gate': gate.toJson()});
    final t = _tracks[trackId] ?? (throw _notFound('Track $trackId'));
    _tracks[trackId] = t.copyWith(gate: gate);
    return _trackWithStats(_tracks[trackId]!);
  }

  @override
  Future<RiderHistory> riderHistory(int riderId) async {
    await _tick('riderHistory', {'id': riderId});
    final rider = _rider(riderId);
    final byTrack = <int, List<HistoryRide>>{};
    for (final r in _live) {
      if (r.trackId == null) continue;
      final mine = r.laps.where((l) => l.isComplete && l.rider?.id == riderId).toList();
      if (mine.isEmpty) continue;
      final times = mine.map((l) => l.durationS).toList();
      final mean = times.reduce((a, b) => a + b) / times.length;
      final sd = times.length < 2
          ? null
          : math.sqrt(times.map((t) => (t - mean) * (t - mean)).reduce((a, b) => a + b) / (times.length - 1));
      byTrack.putIfAbsent(r.trackId!, () => []).add(HistoryRide(
            rideId: r.id,
            startedAt: r.startedAt,
            bestS: times.reduce(math.min),
            completeLaps: mine.length,
            stddevS: sd == null ? null : _round(sd),
          ));
    }
    final entries = byTrack.entries.map((e) {
      e.value.sort((a, b) => a.startedAt.compareTo(b.startedAt));
      final pb = e.value.reduce((a, b) => a.bestS! <= b.bestS! ? a : b);
      return TrackHistory(track: _trackWithStats(_tracks[e.key]!), pbS: pb.bestS, pbRideId: pb.rideId, rides: e.value);
    }).toList();
    // Group by venue (newest venue activity first), newest track first inside a venue.
    DateTime last(TrackHistory t) => t.rides.last.startedAt;
    final venueLast = <int, DateTime>{};
    for (final t in entries) {
      final v = t.track.venueId;
      if (venueLast[v] == null || last(t).isAfter(venueLast[v]!)) venueLast[v] = last(t);
    }
    entries.sort((a, b) {
      final v = venueLast[b.track.venueId]!.compareTo(venueLast[a.track.venueId]!);
      if (a.track.venueId != b.track.venueId) return v;
      return last(b).compareTo(last(a));
    });
    return RiderHistory(rider: rider, tracks: entries);
  }
}

class _FakeRide {
  _FakeRide({
    required this.id,
    required this.startedAt,
    required this.source,
    required this.activityType,
    required this.trackId,
    required this.defaultRider,
    required this.laps,
    required this.motos,
    required this.points,
    required this.confidence,
    required this.zone,
    required this.gate,
    required this.needsConfirm,
  });
  final int id;
  final DateTime startedAt;
  final String source;
  String activityType;
  final int? trackId;
  RiderChip defaultRider;
  List<Lap> laps;
  final List<Moto> motos;
  final List<RidePoint> points;
  final double confidence;
  Zone? zone;
  final Gate? gate;
  bool needsConfirm;
}

class _SimLap {
  _SimLap(this.idx, this.moto, this.start, this.end, this.kind, this.reason, this.sectors);
  final int idx, moto;
  final double start, end;
  final String kind;
  final String? reason;
  final List<double>? sectors;
}

class _Sim {
  _Sim(this.points, this.laps, this.motos, this.entry, this.exit);
  final List<RidePoint> points;
  final List<_SimLap> laps;
  final List<Moto> motos;
  final double entry, exit;
}

/// A synthetic closed track: an ellipse with a 3-lobe and a 2-wave distortion.
/// The start/finish line sits at theta = 0.
class _Loop {
  _Loop({
    required this.centreLat,
    required this.centreLon,
    required this.rx,
    required this.ry,
    required this.lobe,
    required this.wave,
  });
  final double centreLat, centreLon, rx, ry, lobe, wave;

  double get _mPerLon => 111320 * math.cos(centreLat * math.pi / 180);

  (double, double) xy(double th) =>
      (rx * math.cos(th) + lobe * math.cos(3 * th), ry * math.sin(th) + wave * math.sin(2 * th));

  LatLon ll(double x, double y) => LatLon(centreLat + y / 111320, centreLon + x / _mPerLon);

  double dsdth(double th) {
    const h = 1e-4;
    final (x1, y1) = xy(th - h);
    final (x2, y2) = xy(th + h);
    return math.sqrt((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1)) / (2 * h);
  }

  double get length {
    var s = 0.0;
    const n = 720;
    for (var i = 0; i < n; i++) {
      s += dsdth(2 * math.pi * i / n) * 2 * math.pi / n;
    }
    return s;
  }

  Gate gate() {
    final (x, y) = xy(0);
    final (x2, y2) = xy(0.01);
    final tx = x2 - x, ty = y2 - y;
    final n = math.sqrt(tx * tx + ty * ty);
    final px = -ty / n * 10, py = tx / n * 10; // 20 m gate across the track
    return Gate(ll(x - px, y - py), ll(x + px, y + py));
  }

  double speedAt(double th) => 12 * (0.68 + 0.32 * math.sin(2 * th + 0.6));

  /// 1 Hz simulation: parking lot -> join mid-loop -> laps -> pits -> ... -> parking lot.
  _Sim simulate(math.Random rnd, List<int> motoLaps, double Function(int moto) skillOf) {
    final pts = <RidePoint>[];
    final laps = <_SimLap>[];
    final motos = <Moto>[];
    final park = (-rx - 70.0, -ry - 60.0);
    var t = 0.0;
    var px = park.$1, py = park.$2;

    void emit(double x, double y, double v) {
      final p = ll(x + (rnd.nextDouble() - 0.5) * 1.5, y + (rnd.nextDouble() - 0.5) * 1.5);
      pts.add(RidePoint(t, p.lat, p.lon, double.parse(v.toStringAsFixed(2))));
      t += 1;
    }

    void travel(double tx, double ty, int secs) {
      for (var i = 0; i < secs; i++) {
        final f = i / secs;
        emit(px + (tx - px) * f, py + (ty - py) * f, secs == 0 ? 0 : 6.5);
      }
      px = tx;
      py = ty;
    }

    void idle(int secs) {
      for (var i = 0; i < secs; i++) {
        emit(px, py, 0);
      }
    }

    idle(30);
    double? entry;
    var idx = 0;
    for (var m = 0; m < motoLaps.length; m++) {
      final moto = m + 1;
      final skill = skillOf(moto);
      const join = math.pi / 3; // joins mid-loop, after the line
      final (jx, jy) = xy(join);
      travel(jx, jy, 35);
      final motoStart = t;
      entry ??= t;
      var th = join;
      final crossings = <double>[];
      final quarters = <double>[];
      final exitTh = 2 * math.pi * (motoLaps[m] + 1) + 0.6 * 2 * math.pi;
      var lapFactor = skill * (0.97 + rnd.nextDouble() * 0.05);
      final slowLap = moto == 2 ? 2 : -1;
      while (th < exitTh) {
        final (x, y) = xy(th);
        final lapNo = crossings.length;
        var v = speedAt(th) * lapFactor * (lapNo == slowLap ? 0.55 : 1.0);
        if (lapNo == 0 || th > exitTh - 1.2 * math.pi) v *= 0.8;
        emit(x, y, v);
        final prev = th;
        th += v / dsdth(th);
        // quarter crossings give the 4 sector times and the line crossings
        final q0 = (prev / (math.pi / 2)).floor(), q1 = (th / (math.pi / 2)).floor();
        if (q1 > q0) {
          final bound = q1 * math.pi / 2;
          final tc = (t - 1) + (bound - prev) / (th - prev);
          quarters.add(tc);
          if (q1 % 4 == 0) {
            crossings.add(tc);
            lapFactor = skill * (0.97 + rnd.nextDouble() * 0.05);
          }
        }
      }
      final motoExit = t;
      final (ex, ey) = xy(th);
      px = ex;
      py = ey;
      double r3(double v) => (v * 1000).roundToDouble() / 1000;
      // out lap
      laps.add(_SimLap(++idx, moto, r3(motoStart), r3(crossings.first), 'out', null, null));
      for (var i = 0; i + 1 < crossings.length; i++) {
        final a = crossings[i], b = crossings[i + 1];
        final qs = quarters.where((q) => q >= a - 1e-9 && q <= b + 1e-9).toList();
        final sectors = qs.length == 5 ? [for (var k = 0; k < 4; k++) r3(qs[k + 1] - qs[k])] : null;
        final slow = i + 1 == slowLap;
        laps.add(_SimLap(++idx, moto, r3(a), r3(b), slow ? 'partial' : 'complete',
            slow ? 'pit_stop' : null, sectors));
      }
      laps.add(_SimLap(++idx, moto, r3(crossings.last), r3(motoExit), 'in', null, null));
      motos.add(Moto(moto: moto, startS: r3(motoStart), endS: r3(motoExit)));
      travel(park.$1 + 10, park.$2, 35);
      if (m + 1 < motoLaps.length) idle(150);
    }
    final exit = motos.last.endS;
    idle(20);
    return _Sim(pts, laps, motos, entry!, exit);
  }
}
