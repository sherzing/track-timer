// Parses API responses saved from a real instance, so a null the samples don't cover shows up
// here instead of as a crash in the browser. The data is personal and never lives in the repo:
//   TT_REAL_JSON=<dir with ride-*.json, list.json, tracks.json, riders.json, settings.json> flutter test test/real_data_test.dart
// Skipped when TT_REAL_JSON is not set.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:track_timer/api/models.dart';

void main() {
  final dir = Platform.environment['TT_REAL_JSON'];
  dynamic load(String name) => jsonDecode(File('$dir/$name').readAsStringSync());

  test('real API responses parse', () {
    final rides = Directory(dir!).listSync().whereType<File>().where((f) => f.uri.pathSegments.last.startsWith('ride-') && f.path.endsWith('.json'));
    for (final f in rides) {
      try {
        RideDetail.fromJson(jsonDecode(f.readAsStringSync()) as Map<String, dynamic>);
      } catch (e) {
        fail('${f.path}: $e');
      }
    }
    for (final r in load('list.json') as List) {
      RideSummary.fromJson(r as Map<String, dynamic>);
    }
    for (final t in load('tracks.json') as List) {
      Track.fromJson(t as Map<String, dynamic>);
    }
    for (final r in load('riders.json') as List) {
      Rider.fromJson(r as Map<String, dynamic>);
    }
    Settings.fromJson(load('settings.json') as Map<String, dynamic>);
  }, skip: dir == null ? 'TT_REAL_JSON not set' : false);
}
