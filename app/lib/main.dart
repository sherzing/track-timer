import 'package:flutter/material.dart';

import 'api/api.dart';
import 'api/fake_api.dart';
import 'api/http_api.dart';
import 'app.dart';

/// `--dart-define=FAKE_API=true` runs the app on in-memory demo data (password: demo).
const fakeApi = bool.fromEnvironment('FAKE_API');

void main() {
  final Api api = fakeApi
      ? FakeApi(loggedIn: false, latency: const Duration(milliseconds: 250))
      : HttpApi();
  runApp(TrackTimerApp(api: api));
}
