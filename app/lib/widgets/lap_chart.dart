import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'common.dart';

/// Best lap per ride over time. Lower is better, so the y axis is inverted (faster = higher).
class LapChartPainter extends CustomPainter {
  LapChartPainter(this.data, {required this.color, required this.gridColor, required this.labelStyle});

  final List<(DateTime, double)> data;
  final Color color;
  final Color gridColor;
  final TextStyle labelStyle;

  @override
  void paint(Canvas canvas, Size size) {
    const left = 44.0, bottom = 4.0, top = 6.0;
    final w = size.width - left - 6, h = size.height - top - bottom;
    if (w <= 0 || h <= 0) return;
    if (data.isEmpty) {
      _text(canvas, 'no complete laps', Offset(left, size.height / 2 - 6));
      return;
    }
    final sorted = [...data]..sort((a, b) => a.$1.compareTo(b.$1));
    var lo = sorted.map((e) => e.$2).reduce(math.min);
    var hi = sorted.map((e) => e.$2).reduce(math.max);
    final best = lo, worst = hi;
    if (hi - lo < 1) {
      lo -= 0.5;
      hi += 0.5;
    }
    final pad = (hi - lo) * 0.1;
    lo -= pad;
    hi += pad;
    final t0 = sorted.first.$1.millisecondsSinceEpoch.toDouble();
    final t1 = sorted.last.$1.millisecondsSinceEpoch.toDouble();
    double x(DateTime t) => sorted.length == 1 || t1 == t0
        ? left + w / 2
        : left + (t.millisecondsSinceEpoch - t0) / (t1 - t0) * w;
    double y(double v) => top + (v - lo) / (hi - lo) * h; // faster (smaller) = higher

    final grid = Paint()
      ..color = gridColor
      ..strokeWidth = 1;
    for (final v in {best, worst}) {
      canvas.drawLine(Offset(left, y(v)), Offset(left + w, y(v)), grid);
      _text(canvas, fmtLap(v), Offset(0, y(v) - 6));
    }

    final line = Paint()
      ..color = color
      ..strokeWidth = 2.5
      ..style = PaintingStyle.stroke;
    final path = Path();
    for (var i = 0; i < sorted.length; i++) {
      final p = Offset(x(sorted[i].$1), y(sorted[i].$2));
      i == 0 ? path.moveTo(p.dx, p.dy) : path.lineTo(p.dx, p.dy);
    }
    canvas.drawPath(path, line);
    final dot = Paint()..color = color;
    for (final e in sorted) {
      canvas.drawCircle(Offset(x(e.$1), y(e.$2)), 3.5, dot);
    }
  }

  void _text(Canvas canvas, String s, Offset at) {
    final tp = TextPainter(
      text: TextSpan(text: s, style: labelStyle.copyWith(fontFeatures: tabular)),
      textDirection: TextDirection.ltr,
    )..layout();
    tp.paint(canvas, at);
  }

  @override
  bool shouldRepaint(LapChartPainter old) => old.data != data || old.color != color;
}
