import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:track_timer/api/api.dart';
import 'package:track_timer/api/fake_api.dart';
import 'package:track_timer/app.dart';
import 'package:track_timer/screens/gate_editor_screen.dart';
import 'package:track_timer/screens/ride_screen.dart';
import 'package:track_timer/screens/upload_screen.dart';
import 'package:track_timer/widgets/common.dart';
import 'package:track_timer/widgets/ride_map.dart';

/// Phone-sized test surface (375 px wide).
void phone(WidgetTester tester, {double height = 812}) {
  tester.view.physicalSize = Size(375 * 3, height * 3);
  tester.view.devicePixelRatio = 3;
  addTearDown(tester.view.reset);
}

Widget host(Api api, Widget child) => ApiScope(
      api: api,
      child: MaterialApp(theme: buildTheme(), home: child),
    );

void main() {
  setUpAll(() => MapConfig.tilesEnabled = false);

  testWidgets('ride list is grouped by date, newest first, with rider chips', (tester) async {
    phone(tester, height: 1400);
    final api = FakeApi();
    await tester.pumpWidget(TrackTimerApp(api: api));
    await tester.pumpAndSettle();

    final rides = await api.rides();
    final newestDay = fmtDay(rides.first.startedAt);
    final olderDay = fmtDay(rides.firstWhere((r) => fmtDay(r.startedAt) != newestDay).startedAt);
    final dNew = find.text(newestDay), dOld = find.text(olderDay);
    expect(dNew, findsOneWidget);
    expect(dOld, findsOneWidget);
    expect(tester.getTopLeft(dNew).dy, lessThan(tester.getTopLeft(dOld).dy));

    // Ride 1 has laps by Dad and Kid A -> two chips in its row.
    final row1 = find.byKey(const Key('ride-1'));
    expect(find.descendant(of: row1, matching: find.byType(RiderChipView)), findsNWidgets(2));
    expect(find.descendant(of: row1, matching: find.text('Kid A')), findsOneWidget);
    // Ride 4 needs confirmation -> "check" badge.
    expect(find.descendant(of: find.byKey(const Key('ride-4')), matching: find.text('check')), findsOneWidget);
    // The road run has no laps.
    expect(find.text('no laps detected'), findsOneWidget);
  });

  testWidgets('multi-select rides + set rider calls assign with the selected ids', (tester) async {
    phone(tester, height: 1400);
    final api = FakeApi();
    await tester.pumpWidget(TrackTimerApp(api: api));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('select-rides')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('ride-2')));
    await tester.tap(find.byKey(const Key('ride-3')));
    await tester.pumpAndSettle();
    expect(find.text('2 selected'), findsOneWidget);

    await tester.tap(find.byKey(const Key('set-rider-rides')));
    await tester.pumpAndSettle();
    final sheet = find.byType(BottomSheet);
    expect(sheet, findsOneWidget);
    await tester.tap(find.descendant(of: sheet, matching: find.text('Kid B')));
    await tester.pumpAndSettle();

    final call = api.calls.lastWhere((c) => c.name == 'assignRides');
    expect((call.args['ride_ids'] as List<int>).toSet(), {2, 3});
    expect(call.args['rider_id'], 3);
    // Selection mode is left and ride 2 now shows only Kid B.
    expect(find.text('2 selected'), findsNothing);
    final row2 = find.byKey(const Key('ride-2'));
    expect(find.descendant(of: row2, matching: find.text('Kid B')), findsOneWidget);
    expect(find.descendant(of: row2, matching: find.text('Kid A')), findsNothing);
  });

  testWidgets('long-press enters select mode too', (tester) async {
    phone(tester, height: 1400);
    final api = FakeApi();
    await tester.pumpWidget(TrackTimerApp(api: api));
    await tester.pumpAndSettle();
    await tester.longPress(find.byKey(const Key('ride-1')));
    await tester.pumpAndSettle();
    expect(find.text('1 selected'), findsOneWidget);
  });

  testWidgets('ride view greys partial laps and shows the confirm banner', (tester) async {
    phone(tester, height: 3200);
    final api = FakeApi();
    await tester.pumpWidget(host(api, const RideScreen(rideId: 4)));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('confirm-banner')), findsOneWidget);
    expect(find.text('Is this where you joined and left the track?'), findsOneWidget);

    final detail = await api.ride(4);
    final out = detail.laps.firstWhere((l) => l.kind == 'out');
    final complete = detail.laps.firstWhere((l) => l.isComplete);
    expect(tester.widget<Opacity>(find.byKey(Key('lap-${out.idx}'))).opacity, lessThan(1));
    expect(find.descendant(of: find.byKey(Key('lap-${out.idx}')), matching: find.text('out lap')), findsOneWidget);
    expect(tester.widget<Opacity>(find.byKey(Key('lap-${complete.idx}'))).opacity, 1);
    expect(find.text('Moto 1'), findsOneWidget);
    expect(find.text(fmtLap(detail.bestLap!.durationS)), findsWidgets);

    await tester.tap(find.byKey(const Key('zone-ok')));
    await tester.pumpAndSettle();
    final call = api.calls.lastWhere((c) => c.name == 'confirmZone');
    expect(call.args['entry_s'], detail.zone!.entryS);
    expect(call.args['exit_s'], detail.zone!.exitS);
    expect(find.byKey(const Key('confirm-banner')), findsNothing);
  });

  testWidgets('ride view: partial pit-stop lap greyed with reason; select laps + set rider', (tester) async {
    phone(tester, height: 3200);
    final api = FakeApi();
    await tester.pumpWidget(host(api, const RideScreen(rideId: 1)));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('confirm-banner')), findsNothing);
    final detail = await api.ride(1);
    final partial = detail.laps.firstWhere((l) => l.kind == 'partial');
    expect(tester.widget<Opacity>(find.byKey(Key('lap-${partial.idx}'))).opacity, lessThan(1));
    expect(find.text('partial · pit stop'), findsOneWidget);
    expect(find.text('Moto 2'), findsOneWidget);

    await tester.longPress(find.byKey(const Key('lap-2')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('lap-3')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('set-rider-laps')));
    await tester.pumpAndSettle();
    await tester.tap(find.descendant(of: find.byType(BottomSheet), matching: find.text('Kid B')));
    await tester.pumpAndSettle();
    final call = api.calls.lastWhere((c) => c.name == 'assignLaps');
    expect(call.args['lap_idxs'], [2, 3]);
    expect(call.args['rider_id'], 3);
    final after = await api.ride(1);
    expect(after.laps.firstWhere((l) => l.idx == 2).rider?.name, 'Kid B');
    expect(after.laps.firstWhere((l) => l.idx == 4).rider?.name, 'Dad');
  });

  testWidgets('upload screen shows a status for every file', (tester) async {
    phone(tester);
    final api = FakeApi();
    await tester.pumpWidget(host(
      api,
      UploadScreen(
        pick: () async => [
          const UploadFile('sat-moto.fit', [1, 2, 3]),
          const UploadFile('sat-moto.fit', [1, 2, 3]),
          const UploadFile('notes.txt', [1]),
          const UploadFile('empty.csv', []),
        ],
      ),
    ));
    await tester.tap(find.byKey(const Key('pick-files')));
    await tester.pumpAndSettle();

    expect(find.text('1 imported · 1 duplicate · 2 error'), findsOneWidget);
    expect(find.textContaining('imported'), findsWidgets);
    expect(find.textContaining('duplicate — Already imported.'), findsOneWidget);
    expect(find.textContaining('error — Unsupported file type'), findsOneWidget);
    expect(find.textContaining('error — The file is empty'), findsOneWidget);
    expect(api.calls.where((c) => c.name == 'upload'), hasLength(1));
  });

  testWidgets('login screen, then a 401 bounces back to login', (tester) async {
    phone(tester);
    final api = FakeApi(loggedIn: false);
    await tester.pumpWidget(TrackTimerApp(api: api));
    await tester.pumpAndSettle();
    expect(find.text('Log in'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('password')), 'wrong');
    await tester.tap(find.text('Log in'));
    await tester.pumpAndSettle();
    expect(find.text('Wrong password.'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('password')), 'demo');
    await tester.tap(find.text('Log in'));
    await tester.pumpAndSettle();
    expect(find.text('Rides'), findsWidgets);
    expect(find.text('Log in'), findsNothing);

    api.expireSession();
    await tester.tap(find.text('Riders'));
    await tester.pumpAndSettle();
    expect(find.text('Log in'), findsOneWidget);
  });

  testWidgets('riders, rider history, tracks and settings render', (tester) async {
    phone(tester, height: 1400);
    final api = FakeApi();
    await tester.pumpWidget(TrackTimerApp(api: api));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Riders'));
    await tester.pumpAndSettle();
    expect(find.text('KX85'), findsOneWidget);
    await tester.tap(find.text('Kid A').first);
    await tester.pumpAndSettle();
    expect(find.text('DMX season 26/27'), findsOneWidget);
    expect(find.text('DMX season 25/26'), findsOneWidget);
    expect(find.text('PB'), findsWidgets);
    await tester.pageBack();
    await tester.pumpAndSettle();

    await tester.tap(find.text('Tracks'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('track-1')), findsOneWidget);
    expect(find.textContaining('motocross · season'), findsWidgets);

    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('Watch is with …'), findsOneWidget);
    await tester.tap(find.byKey(const Key('watch-wearer')));
    await tester.pumpAndSettle();
    await tester.tap(find.descendant(of: find.byType(BottomSheet), matching: find.text('Kid A')));
    await tester.pumpAndSettle();
    expect(api.calls.last.name, 'updateSettings');
    expect(api.calls.last.args['watch_wearer_id'], 2);
  });

  testWidgets('confirm banner: Fix shows the range slider, Confirm sends the zone', (tester) async {
    phone(tester, height: 1600);
    final api = FakeApi();
    await tester.pumpWidget(host(api, const RideScreen(rideId: 4)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('zone-fix')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('zone-slider')), findsOneWidget);
    expect(find.text('Confirm'), findsOneWidget);
    await tester.tap(find.byKey(const Key('zone-ok')));
    await tester.pumpAndSettle();
    expect(api.calls.where((c) => c.name == 'confirmZone'), hasLength(1));
    expect(find.byKey(const Key('confirm-banner')), findsNothing);
  });

  testWidgets('gate editor: tap A, tap B, save calls PUT gate', (tester) async {
    phone(tester);
    final api = FakeApi();
    final ride = await api.ride(1);
    await tester.pumpWidget(host(
      api,
      GateEditorScreen(trackId: 1, trackLabel: 'DMX', gate: ride.gate, points: ride.points),
    ));
    await tester.pumpAndSettle();
    final map = find.byType(RideMap);
    final c = tester.getCenter(map);
    await tester.tapAt(c - const Offset(30, 0));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(c + const Offset(30, 0));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    final call = api.calls.lastWhere((c) => c.name == 'setGate');
    expect(call.args['track_id'], 1);
    final g = call.args['gate'] as Map<String, dynamic>;
    expect((g['a'] as Map)['lon'], lessThan((g['b'] as Map)['lon'] as double));
  });
}
