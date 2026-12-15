import 'package:flutter/foundation.dart';

import 'models.dart';

export 'models.dart';

/// A non-2xx answer from the API: `{"error": "<code>", "message": "<text>"}`.
class ApiException implements Exception {
  final int status;
  final String code;
  final String message;
  const ApiException(this.status, this.code, this.message);
  @override
  String toString() => message.isNotEmpty ? message : '$code ($status)';
}

class UnauthorizedException extends ApiException {
  const UnauthorizedException([String message = 'Please log in again.'])
      : super(401, 'unauthorized', message);
}

/// The API contract of slice 01. [HttpApi] talks to the Rust backend, [FakeApi] is in memory.
abstract class Api {
  /// null = not checked yet, false = logged out (any 401 sets this), true = logged in.
  final ValueNotifier<bool?> session = ValueNotifier<bool?>(null);

  Future<Health> health();
  Future<void> login(String password);
  Future<void> logout();

  Future<List<Rider>> riders();
  Future<Rider> createRider({required String name, required String color, String? bike});
  Future<Rider> updateRider(int id, {String? name, String? color, String? bike, bool clearBike = false});

  Future<Settings> settings();
  Future<Settings> updateSettings({int? watchWearerId, int? ownerId});

  Future<List<UploadResult>> upload(List<UploadFile> files);

  Future<List<RideSummary>> rides({DateTime? from, DateTime? to});
  Future<RideDetail> ride(int id);
  Future<RideDetail> setActivityType(int id, String activityType);
  Future<List<RideSummary>> assignRides(List<int> rideIds, int riderId);
  Future<RideDetail> assignLaps(int rideId, int riderId, {List<int>? lapIdxs, int? moto});
  Future<RideDetail> confirmZone(int rideId, double entryS, double exitS);
  Future<void> deleteRide(int id);

  Future<List<RideSummary>> trash();
  Future<RideSummary> restore(int id);
  Future<int> emptyTrash();

  Future<List<Track>> tracks();
  Future<Track> updateTrack(int id, {String? label, String? type, String? kind});
  Future<Track> setGate(int trackId, Gate gate);

  Future<RiderHistory> riderHistory(int riderId);
}
