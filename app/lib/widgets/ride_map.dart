import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter_map/flutter_map.dart';
import 'package:latlong2/latlong.dart';

import '../api/models.dart';

const _osm = 'https://tile.openstreetmap.org/{z}/{x}/{y}.png';
const _esri =
    'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}';
const userAgentPackage = 'dev.tracktimer.track_timer';

/// Map settings shared by all maps. Tests switch tiles off (no network in widget tests).
class MapConfig {
  static bool tilesEnabled = true;
  static bool satellite = false;
}

LatLng toLatLng(LatLon p) => LatLng(p.lat, p.lon);

/// Position on the trace at ride time [t] (linear interpolation).
LatLng? positionAt(List<RidePoint> pts, double t) {
  if (pts.isEmpty) return null;
  if (t <= pts.first.t) return LatLng(pts.first.lat, pts.first.lon);
  if (t >= pts.last.t) return LatLng(pts.last.lat, pts.last.lon);
  var lo = 0, hi = pts.length - 1;
  while (hi - lo > 1) {
    final mid = (lo + hi) >> 1;
    if (pts[mid].t <= t) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  final a = pts[lo], b = pts[hi];
  final f = b.t == a.t ? 0.0 : (t - a.t) / (b.t - a.t);
  return LatLng(a.lat + (b.lat - a.lat) * f, a.lon + (b.lon - a.lon) * f);
}

/// Slow red -> yellow -> fast green.
Color speedColor(double f) => HSVColor.fromAHSV(1, 120 * f.clamp(0.0, 1.0), 0.9, 0.95).toColor();

/// Coloured polyline segments for the points in [start, end], bucketed by speed.
List<Polyline> speedPolylines(List<RidePoint> pts, double start, double end, {double width = 5}) {
  final lap = pts.where((p) => p.t >= start && p.t <= end).toList();
  if (lap.length < 2) return const [];
  final speeds = lap.map((p) => p.speed).toList()..sort();
  final lo = speeds[(speeds.length * 0.05).floor()];
  final hi = speeds[math.min(speeds.length - 1, (speeds.length * 0.95).floor())];
  int bucket(double v) => hi - lo < 0.01 ? 5 : (((v - lo) / (hi - lo)).clamp(0.0, 1.0) * 10).round();
  final out = <Polyline>[];
  var current = <LatLng>[LatLng(lap.first.lat, lap.first.lon)];
  var b = bucket(lap.first.speed);
  for (var i = 1; i < lap.length; i++) {
    final p = LatLng(lap[i].lat, lap[i].lon);
    current.add(p);
    final nb = bucket(lap[i].speed);
    if (nb != b || i == lap.length - 1) {
      out.add(Polyline(points: current, color: speedColor(b / 10), strokeWidth: width));
      current = [p];
      b = nb;
    }
  }
  return out;
}

class MapMarker {
  const MapMarker(this.point, this.label, this.color, {this.icon});
  final LatLng point;
  final String label;
  final Color color;
  final IconData? icon;
}

/// The ride map: whole trace thin grey, selected lap coloured by speed, the gate and markers.
class RideMap extends StatefulWidget {
  const RideMap({
    super.key,
    required this.points,
    this.lapStart,
    this.lapEnd,
    this.gate,
    this.markers = const [],
    this.onTap,
    this.height = 300,
    this.fitTo,
  });

  final List<RidePoint> points;
  final double? lapStart;
  final double? lapEnd;
  final Gate? gate;
  final List<MapMarker> markers;
  final void Function(LatLng)? onTap;
  final double? height;
  final List<LatLng>? fitTo;

  @override
  State<RideMap> createState() => _RideMapState();
}

class _RideMapState extends State<RideMap> {
  @override
  Widget build(BuildContext context) {
    final trace = [for (final p in widget.points) LatLng(p.lat, p.lon)];
    final fit = widget.fitTo ??
        (trace.isNotEmpty
            ? trace
            : [if (widget.gate != null) toLatLng(widget.gate!.a), if (widget.gate != null) toLatLng(widget.gate!.b)]);
    if (fit.isEmpty) {
      return SizedBox(height: widget.height, child: const Center(child: Text('No GPS points')));
    }
    final camera = fit.length >= 2 && !_samePoint(fit)
        ? MapOptions(
            initialCameraFit: CameraFit.coordinates(coordinates: fit, padding: const EdgeInsets.all(28)),
            maxZoom: 20,
            onTap: widget.onTap == null ? null : (_, ll) => widget.onTap!(ll),
            interactionOptions: const InteractionOptions(flags: InteractiveFlag.all & ~InteractiveFlag.rotate),
          )
        : MapOptions(
            initialCenter: fit.first,
            initialZoom: 17,
            maxZoom: 20,
            onTap: widget.onTap == null ? null : (_, ll) => widget.onTap!(ll),
            interactionOptions: const InteractionOptions(flags: InteractiveFlag.all & ~InteractiveFlag.rotate),
          );

    final map = FlutterMap(
      options: camera,
      children: [
        if (MapConfig.tilesEnabled)
          TileLayer(
            urlTemplate: MapConfig.satellite ? _esri : _osm,
            userAgentPackageName: userAgentPackage,
            maxNativeZoom: MapConfig.satellite ? 19 : 19,
          ),
        PolylineLayer(polylines: [
          if (trace.length >= 2)
            Polyline(points: trace, color: Colors.grey.withValues(alpha: 0.75), strokeWidth: 2),
          if (widget.lapStart != null && widget.lapEnd != null)
            ...speedPolylines(widget.points, widget.lapStart!, widget.lapEnd!),
          if (widget.gate != null) ...[
            Polyline(
              points: [toLatLng(widget.gate!.a), toLatLng(widget.gate!.b)],
              color: Colors.black,
              strokeWidth: 9,
            ),
            Polyline(
              points: [toLatLng(widget.gate!.a), toLatLng(widget.gate!.b)],
              color: Colors.white,
              strokeWidth: 5,
            ),
          ],
        ]),
        MarkerLayer(markers: [
          for (final m in widget.markers)
            Marker(
              point: m.point,
              width: 44,
              height: 44,
              child: Tooltip(
                message: m.label,
                child: Container(
                  alignment: Alignment.center,
                  margin: const EdgeInsets.all(8),
                  decoration: BoxDecoration(
                    color: m.color,
                    shape: BoxShape.circle,
                    border: Border.all(color: Colors.white, width: 2),
                  ),
                  child: m.icon != null
                      ? Icon(m.icon, size: 16, color: Colors.white)
                      : Text(m.label,
                          style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: Colors.white)),
                ),
              ),
            ),
        ]),
      ],
    );

    return SizedBox(
      height: widget.height,
      child: ClipRRect(
        borderRadius: BorderRadius.circular(12),
        child: Stack(children: [
          Positioned.fill(child: map),
          Positioned(
            right: 6,
            top: 6,
            child: Material(
              color: Colors.black54,
              shape: const CircleBorder(),
              child: IconButton(
                tooltip: MapConfig.satellite ? 'Street map' : 'Satellite',
                icon: Icon(MapConfig.satellite ? Icons.map : Icons.satellite_alt, color: Colors.white),
                onPressed: () => setState(() => MapConfig.satellite = !MapConfig.satellite),
              ),
            ),
          ),
          if (MapConfig.tilesEnabled)
            Positioned(
              left: 6,
              bottom: 4,
              child: Text(
                MapConfig.satellite ? '© Esri World Imagery' : '© OpenStreetMap contributors',
                style: const TextStyle(fontSize: 10, color: Colors.white70, shadows: [Shadow(blurRadius: 3)]),
              ),
            ),
        ]),
      ),
    );
  }

  bool _samePoint(List<LatLng> pts) => pts.every((p) => p == pts.first);
}
