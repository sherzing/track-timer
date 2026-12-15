import 'package:flutter/material.dart';
import 'package:latlong2/latlong.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import '../widgets/ride_map.dart';

/// Move the start/finish line: tap the map to place end A, then end B, then save.
/// (Tap-to-place instead of dragging the markers: simpler and reliable on a phone.)
class GateEditorScreen extends StatefulWidget {
  const GateEditorScreen({
    super.key,
    required this.trackId,
    required this.trackLabel,
    required this.gate,
    this.points = const [],
  });
  final int trackId;
  final String trackLabel;
  final Gate? gate;
  final List<RidePoint> points;

  @override
  State<GateEditorScreen> createState() => _GateEditorScreenState();
}

class _GateEditorScreenState extends State<GateEditorScreen> {
  LatLon? _a;
  LatLon? _b;
  int _placing = 0; // 0 = A, 1 = B
  bool _saving = false;
  late final List<LatLng>? _fit = widget.points.isEmpty && widget.gate != null
      ? _around(widget.gate!)
      : null;

  @override
  void initState() {
    super.initState();
    _a = widget.gate?.a;
    _b = widget.gate?.b;
  }

  // Zoom out a bit around a lone gate (no trace available on the track screen).
  static List<LatLng> _around(Gate g) {
    final c = LatLng((g.a.lat + g.b.lat) / 2, (g.a.lon + g.b.lon) / 2);
    const d = 0.0012;
    return [LatLng(c.latitude - d, c.longitude - d), LatLng(c.latitude + d, c.longitude + d)];
  }

  void _tap(LatLng p) => setState(() {
        final ll = LatLon(p.latitude, p.longitude);
        if (_placing == 0) {
          _a = ll;
          _placing = 1;
        } else {
          _b = ll;
          _placing = 0;
        }
      });

  Future<void> _save() async {
    final api = ApiScope.of(context);
    setState(() => _saving = true);
    final t = await guard(context, () => api.setGate(widget.trackId, Gate(_a!, _b!)));
    if (!mounted) return;
    setState(() => _saving = false);
    if (t != null) {
      showInfo(context, 'Start/finish moved. Every ride on ${t.label} was recomputed.');
      Navigator.of(context).pop(true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final gate = _a != null && _b != null ? Gate(_a!, _b!) : null;
    return Scaffold(
      appBar: AppBar(title: Text('Start/finish · ${widget.trackLabel}')),
      body: SafeArea(
        child: Column(children: [
          Expanded(
            child: Padding(
              padding: const EdgeInsets.all(8),
              child: RideMap(
                points: widget.points,
                gate: gate,
                height: null,
                fitTo: _fit,
                onTap: _tap,
                markers: [
                  if (_a != null) MapMarker(toLatLng(_a!), 'A', Colors.blue.shade700),
                  if (_b != null) MapMarker(toLatLng(_b!), 'B', Colors.purple.shade700),
                ],
              ),
            ),
          ),
          MaxWidth(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12, 0, 12, 12),
              child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                Text(
                  'Tap the map to place end ${_placing == 0 ? 'A' : 'B'} of the line. '
                  'Place it across the track, a bit wider than the track on both sides.',
                ),
                const SizedBox(height: 8),
                Row(children: [
                  Expanded(
                    child: SegmentedButton<int>(
                      segments: const [
                        ButtonSegment(value: 0, label: Text('Place A')),
                        ButtonSegment(value: 1, label: Text('Place B')),
                      ],
                      selected: {_placing},
                      onSelectionChanged: (s) => setState(() => _placing = s.first),
                    ),
                  ),
                  const SizedBox(width: 8),
                  SizedBox(
                    height: 48,
                    child: FilledButton(
                      onPressed: gate == null || _saving ? null : _save,
                      child: Text(_saving ? 'Saving…' : 'Save'),
                    ),
                  ),
                ]),
              ]),
            ),
          ),
        ]),
      ),
    );
  }
}
