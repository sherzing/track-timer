import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import '../api/api.dart';

const accent = Color(0xFFE4572E);

/// The fixed rider palette (8 colours).
const riderPalette = <String>[
  '#E4572E', '#2E86DE', '#27AE60', '#F1C40F',
  '#9B59B6', '#E84393', '#1ABC9C', '#95A5A6',
];

const tabular = [FontFeature.tabularFigures()];

/// Provides the [Api] to the widget tree.
class ApiScope extends InheritedWidget {
  const ApiScope({super.key, required this.api, required super.child});
  final Api api;

  static Api of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<ApiScope>()!.api;

  @override
  bool updateShouldNotify(ApiScope oldWidget) => oldWidget.api != api;
}

/// `95.234` -> `1:35.23`, `null` -> `–`.
String fmtLap(double? s) {
  if (s == null) return '–';
  final neg = s < 0;
  final v = s.abs();
  final m = v ~/ 60;
  final rest = v - m * 60;
  final secs = rest.toStringAsFixed(2).padLeft(5, '0');
  return '${neg ? '-' : ''}${m > 0 ? '$m:$secs' : rest.toStringAsFixed(2)}';
}

/// `0.84` -> `+0.84`, `0` -> `best`.
String fmtDelta(double? s) {
  if (s == null) return '';
  if (s.abs() < 0.0005) return 'best';
  return '${s > 0 ? '+' : '-'}${s.abs().toStringAsFixed(2)}';
}

String fmtDuration(double s) {
  final d = Duration(seconds: s.round());
  final h = d.inHours;
  final m = d.inMinutes % 60;
  final sec = d.inSeconds % 60;
  return h > 0 ? '${h}h ${m.toString().padLeft(2, '0')}m' : '${m}m ${sec.toString().padLeft(2, '0')}s';
}

String fmtClock(double s) {
  final d = Duration(seconds: s.round());
  return '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';
}

String fmtKm(double m) => '${(m / 1000).toStringAsFixed(1)} km';

final _dayFmt = DateFormat('EEE d MMM yyyy');
final _timeFmt = DateFormat('HH:mm');
final _shortDate = DateFormat('d MMM yy');
String fmtDay(DateTime t) => _dayFmt.format(t.toLocal());
String fmtTime(DateTime t) => _timeFmt.format(t.toLocal());
String fmtShortDate(DateTime t) => _shortDate.format(t.toLocal());
final _dayTime = DateFormat('d MMM HH:mm');
String fmtDayTime(DateTime t) => _dayTime.format(t.toLocal());

IconData activityIcon(String type) => switch (type) {
      'motocross' => Icons.two_wheeler,
      'cycling' => Icons.directions_bike,
      'mtb' => Icons.pedal_bike,
      'running' => Icons.directions_run,
      'walking' => Icons.directions_walk,
      _ => Icons.timeline,
    };

/// A small coloured rider chip (display only).
class RiderChipView extends StatelessWidget {
  const RiderChipView(this.name, this.color, {super.key, this.dense = false});
  /// A rider's chip; a grey "no rider" chip when [c] is null.
  RiderChipView.chip(RiderChip? c, {Key? key, bool dense = false})
      : this(c?.name ?? 'no rider', c?.colour ?? Colors.grey.shade400, key: key, dense: dense);

  final String name;
  final Color color;
  final bool dense;

  @override
  Widget build(BuildContext context) {
    final fg = color.computeLuminance() > 0.5 ? Colors.black : Colors.white;
    return Container(
      padding: EdgeInsets.symmetric(horizontal: dense ? 6 : 8, vertical: dense ? 1 : 3),
      decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(12)),
      child: Text(name,
          style: TextStyle(color: fg, fontSize: dense ? 11 : 12, fontWeight: FontWeight.w600)),
    );
  }
}

/// Centres content with a max width so the phone layout looks fine on desktop.
class MaxWidth extends StatelessWidget {
  const MaxWidth({super.key, required this.child, this.width = 760});
  final Widget child;
  final double width;
  @override
  Widget build(BuildContext context) => Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(constraints: BoxConstraints(maxWidth: width), child: child),
      );
}

void showError(BuildContext context, Object e) {
  if (e is UnauthorizedException) return; // the root bounces to login
  ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(
    content: Text(e is ApiException ? e.message : 'Something went wrong: $e'),
    backgroundColor: Colors.red.shade800,
    duration: const Duration(seconds: 6),
  ));
}

void showInfo(BuildContext context, String msg) =>
    ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(msg)));

/// Runs an API call and shows any error as a snack bar. Returns null on error.
Future<T?> guard<T>(BuildContext context, Future<T> Function() f) async {
  try {
    return await f();
  } catch (e) {
    if (context.mounted) showError(context, e);
    return null;
  }
}

/// A full-page error with a retry button. Errors are never hidden.
class ErrorView extends StatelessWidget {
  const ErrorView(this.error, {super.key, required this.onRetry});
  final Object error;
  final VoidCallback onRetry;
  @override
  Widget build(BuildContext context) => Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            const Icon(Icons.error_outline, size: 48, color: Colors.redAccent),
            const SizedBox(height: 12),
            Text(error is ApiException ? (error as ApiException).message : '$error',
                textAlign: TextAlign.center),
            const SizedBox(height: 12),
            FilledButton.icon(onPressed: onRetry, icon: const Icon(Icons.refresh), label: const Text('Retry')),
          ]),
        ),
      );
}

/// Bottom sheet that lets you pick one rider. Returns null when dismissed.
Future<Rider?> pickRider(BuildContext context, {String title = 'Set rider', int? selectedId}) async {
  final api = ApiScope.of(context);
  final riders = await guard(context, api.riders);
  if (riders == null || !context.mounted) return null;
  return showModalBottomSheet<Rider>(
    context: context,
    showDragHandle: true,
    builder: (ctx) => SafeArea(
      child: ListView(shrinkWrap: true, children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
          child: Text(title, style: Theme.of(ctx).textTheme.titleMedium),
        ),
        for (final r in riders)
          ListTile(
            minTileHeight: 56,
            leading: CircleAvatar(backgroundColor: r.colour, radius: 14),
            title: Text(r.name),
            subtitle: r.bike == null ? null : Text(r.bike!),
            trailing: r.id == selectedId ? const Icon(Icons.check) : null,
            onTap: () => Navigator.pop(ctx, r),
          ),
      ]),
    ),
  );
}

Future<bool> confirm(BuildContext context, String title, String body, {String ok = 'OK', bool danger = false}) async {
  final r = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(title),
      content: Text(body),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx, false), child: const Text('Cancel')),
        FilledButton(
          style: danger ? FilledButton.styleFrom(backgroundColor: Colors.red.shade700) : null,
          onPressed: () => Navigator.pop(ctx, true),
          child: Text(ok),
        ),
      ],
    ),
  );
  return r ?? false;
}
