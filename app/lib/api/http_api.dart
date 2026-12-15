import 'dart:convert';

import 'package:http/http.dart' as http;

import 'api.dart';
import 'client_stub.dart' if (dart.library.js_interop) 'client_web.dart';

/// Talks to the Rust backend on the same origin (`/api/...`), using the browser session cookie.
/// `--dart-define=API_BASE=http://host:port` points it elsewhere (dev only).
class HttpApi extends Api {
  HttpApi({http.Client? client, String? base})
      : _client = client ?? createHttpClient(),
        _base = base ?? const String.fromEnvironment('API_BASE');

  final http.Client _client;
  final String _base;

  Uri _uri(String path, [Map<String, String>? query]) {
    final root = _base.isEmpty ? Uri.base : Uri.parse(_base);
    final u = root.resolve(path);
    return query == null || query.isEmpty ? u : u.replace(queryParameters: query);
  }

  Future<dynamic> _send(
    String method,
    String path, {
    Object? body,
    Map<String, String>? query,
  }) async {
    final req = http.Request(method, _uri(path, query));
    if (body != null) {
      req.headers['content-type'] = 'application/json';
      req.body = jsonEncode(body);
    }
    final res = await http.Response.fromStream(await _client.send(req));
    return _handle(res, path);
  }

  dynamic _handle(http.Response res, String path) {
    if (res.statusCode == 401) {
      if (path == '/api/login') {
        throw const ApiException(401, 'unauthorized', 'Wrong password.');
      }
      session.value = false;
      throw const UnauthorizedException();
    }
    if (res.statusCode < 200 || res.statusCode >= 300) {
      var code = 'http_${res.statusCode}';
      var message = 'Request failed (${res.statusCode}).';
      try {
        final j = jsonDecode(res.body) as Map<String, dynamic>;
        code = (j['error'] as String?) ?? code;
        message = (j['message'] as String?) ?? code;
      } catch (_) {
        if (res.body.trim().isNotEmpty) message = '$message ${res.body.trim()}';
      }
      throw ApiException(res.statusCode, code, message);
    }
    if (res.statusCode == 204 || res.body.isEmpty) return null;
    return jsonDecode(res.body);
  }

  List<T> _list<T>(dynamic j, T Function(Map<String, dynamic>) f) =>
      [for (final e in j as List) f(e as Map<String, dynamic>)];

  @override
  Future<Health> health() async => Health.fromJson(await _send('GET', '/api/health'));

  @override
  Future<void> login(String password) async {
    await _send('POST', '/api/login', body: {'password': password});
    session.value = true;
  }

  @override
  Future<void> logout() async {
    try {
      await _send('POST', '/api/logout');
    } finally {
      session.value = false;
    }
  }

  @override
  Future<List<Rider>> riders() async => _list(await _send('GET', '/api/riders'), Rider.fromJson);

  @override
  Future<Rider> createRider({required String name, required String color, String? bike}) async =>
      Rider.fromJson(await _send('POST', '/api/riders', body: {
        'name': name,
        'color': color,
        if (bike != null && bike.isNotEmpty) 'bike': bike,
      }));

  @override
  Future<Rider> updateRider(int id,
          {String? name, String? color, String? bike, bool clearBike = false}) async =>
      Rider.fromJson(await _send('PATCH', '/api/riders/$id', body: {
        'name': ?name,
        'color': ?color,
        if (bike != null || clearBike) 'bike': clearBike ? null : bike,
      }));

  @override
  Future<Settings> settings() async => Settings.fromJson(await _send('GET', '/api/settings'));

  @override
  Future<Settings> updateSettings({int? watchWearerId, int? ownerId}) async =>
      Settings.fromJson(await _send('PUT', '/api/settings', body: {
        'watch_wearer_id': ?watchWearerId,
        'owner_id': ?ownerId,
      }));

  @override
  Future<List<UploadResult>> upload(List<UploadFile> files) async {
    final req = http.MultipartRequest('POST', _uri('/api/uploads'));
    for (final f in files) {
      req.files.add(http.MultipartFile.fromBytes('file', f.bytes, filename: f.name));
    }
    final res = await http.Response.fromStream(await _client.send(req));
    return _list(_handle(res, '/api/uploads'), UploadResult.fromJson);
  }

  String _day(DateTime d) =>
      '${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}';

  @override
  Future<List<RideSummary>> rides({DateTime? from, DateTime? to}) async => _list(
        await _send('GET', '/api/rides', query: {
          if (from != null) 'from': _day(from),
          if (to != null) 'to': _day(to),
        }),
        RideSummary.fromJson,
      );

  @override
  Future<RideDetail> ride(int id) async => RideDetail.fromJson(await _send('GET', '/api/rides/$id'));

  @override
  Future<RideDetail> setActivityType(int id, String activityType) async => RideDetail.fromJson(
      await _send('PATCH', '/api/rides/$id', body: {'activity_type': activityType}));

  @override
  Future<List<RideSummary>> assignRides(List<int> rideIds, int riderId) async => _list(
        await _send('POST', '/api/rides/assign', body: {'ride_ids': rideIds, 'rider_id': riderId}),
        RideSummary.fromJson,
      );

  @override
  Future<RideDetail> assignLaps(int rideId, int riderId, {List<int>? lapIdxs, int? moto}) async =>
      RideDetail.fromJson(await _send('POST', '/api/rides/$rideId/assign-laps', body: {
        'lap_idxs': ?lapIdxs,
        'moto': ?moto,
        'rider_id': riderId,
      }));

  @override
  Future<RideDetail> confirmZone(int rideId, double entryS, double exitS) async =>
      RideDetail.fromJson(await _send('POST', '/api/rides/$rideId/confirm-zone',
          body: {'entry_s': entryS, 'exit_s': exitS}));

  @override
  Future<void> deleteRide(int id) async => _send('DELETE', '/api/rides/$id');

  @override
  Future<List<RideSummary>> trash() async => _list(await _send('GET', '/api/trash'), RideSummary.fromJson);

  @override
  Future<RideSummary> restore(int id) async =>
      RideSummary.fromJson(await _send('POST', '/api/trash/$id/restore'));

  @override
  Future<int> emptyTrash() async {
    final j = await _send('POST', '/api/trash/empty', body: {'confirm': true});
    return (j as Map<String, dynamic>)['deleted'] as int;
  }

  @override
  Future<List<Track>> tracks() async => _list(await _send('GET', '/api/tracks'), Track.fromJson);

  @override
  Future<Track> updateTrack(int id, {String? label, String? type, String? kind}) async =>
      Track.fromJson(await _send('PATCH', '/api/tracks/$id', body: {
        'label': ?label,
        'type': ?type,
        'kind': ?kind,
      }));

  @override
  Future<Track> setGate(int trackId, Gate gate) async =>
      Track.fromJson(await _send('PUT', '/api/tracks/$trackId/gate', body: gate.toJson()));

  @override
  Future<RiderHistory> riderHistory(int riderId) async =>
      RiderHistory.fromJson(await _send('GET', '/api/riders/$riderId/history'));
}
