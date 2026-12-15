import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import '../widgets/ride_map.dart';
import 'gate_editor_screen.dart';

class RideScreen extends StatefulWidget {
  const RideScreen({super.key, required this.rideId});
  final int rideId;
  @override
  State<RideScreen> createState() => _RideScreenState();
}

class _RideScreenState extends State<RideScreen> {
  RideDetail? _ride;
  Object? _error;
  int? _selectedLap;
  bool _lapSelecting = false;
  final Set<int> _lapSel = {};
  bool _fixing = false;
  RangeValues? _fix;
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_ride == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final r = await ApiScope.of(context).ride(widget.rideId);
      if (mounted) _apply(r);
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  void _apply(RideDetail r) => setState(() {
        _ride = r;
        _error = null;
        if (_selectedLap == null || !r.laps.any((l) => l.idx == _selectedLap)) {
          _selectedLap = r.bestLap?.idx ?? (r.laps.isEmpty ? null : r.laps.first.idx);
        }
      });

  Future<void> _run(Future<RideDetail> Function(Api api) f, {String? done}) async {
    final api = ApiScope.of(context);
    setState(() => _busy = true);
    final r = await guard(context, () => f(api));
    if (!mounted) return;
    setState(() => _busy = false);
    if (r != null) {
      _apply(r);
      if (done != null) showInfo(context, done);
    }
  }

  // ---------------------------------------------------------------- actions

  Future<void> _assignSelectedLaps() async {
    final rider = await pickRider(context, title: 'Set rider for ${_lapSel.length} lap(s)');
    if (rider == null || !mounted) return;
    final idxs = _lapSel.toList()..sort();
    await _run((api) => api.assignLaps(widget.rideId, rider.id, lapIdxs: idxs),
        done: '${idxs.length} lap(s) set to ${rider.name}');
    if (mounted) {
      setState(() {
        _lapSelecting = false;
        _lapSel.clear();
      });
    }
  }

  Future<void> _assignMoto(int moto) async {
    final rider = await pickRider(context, title: 'Set rider for moto $moto');
    if (rider == null || !mounted) return;
    await _run((api) => api.assignLaps(widget.rideId, rider.id, moto: moto), done: 'Moto $moto set to ${rider.name}');
  }

  Future<void> _editActivity() async {
    final r = _ride!;
    final picked = await showDialog<String>(
      context: context,
      builder: (ctx) => SimpleDialog(
        title: const Text('Activity type'),
        children: [
          for (final t in activityTypes)
            SimpleDialogOption(
              onPressed: () => Navigator.pop(ctx, t),
              child: SizedBox(
                height: 44,
                child: Row(children: [
                  Icon(activityIcon(t)),
                  const SizedBox(width: 12),
                  Text(humanize(t)),
                  const Spacer(),
                  if (t == r.summary.activityType) const Icon(Icons.check),
                ]),
              ),
            ),
        ],
      ),
    );
    if (picked == null || picked == r.summary.activityType || !mounted) return;
    await _run((api) => api.setActivityType(widget.rideId, picked), done: 'Recomputed as ${humanize(picked)}');
  }

  Future<void> _delete() async {
    final ok = await confirm(context, 'Delete ride?',
        'The ride moves to the trash. You can restore it from Settings → Trash until you empty the trash.',
        ok: 'Move to trash', danger: true);
    if (!ok || !mounted) return;
    final api = ApiScope.of(context);
    final done = await guard(context, () async {
      await api.deleteRide(widget.rideId);
      return true;
    });
    if (done == true && mounted) Navigator.of(context).pop(true);
  }

  Future<void> _moveGate() async {
    final r = _ride!;
    final saved = await Navigator.of(context).push<bool>(MaterialPageRoute(
      builder: (_) => GateEditorScreen(
        trackId: r.summary.track!.id,
        trackLabel: r.summary.track!.label,
        gate: r.gate,
        points: r.points,
      ),
    ));
    if (saved == true && mounted) {
      _selectedLap = null;
      await _load();
    }
  }

  // ---------------------------------------------------------------- build

  @override
  Widget build(BuildContext context) {
    final r = _ride;
    return Scaffold(
      appBar: AppBar(
        leading: _lapSelecting
            ? IconButton(
                tooltip: 'Cancel selection',
                icon: const Icon(Icons.close),
                onPressed: () => setState(() {
                  _lapSelecting = false;
                  _lapSel.clear();
                }),
              )
            : null,
        title: Text(_lapSelecting
            ? '${_lapSel.length} lap(s) selected'
            : r == null
                ? 'Ride'
                : fmtDayTime(r.summary.startedAt)),
        actions: [
          if (r != null && !_lapSelecting) ...[
            if (r.laps.isNotEmpty)
              IconButton(
                key: const Key('select-laps'),
                tooltip: 'Select laps',
                icon: const Icon(Icons.checklist),
                onPressed: () => setState(() => _lapSelecting = true),
              ),
            IconButton(
              key: const Key('delete-ride'),
              tooltip: 'Delete ride',
              icon: const Icon(Icons.delete_outline),
              onPressed: _delete,
            ),
            if (r.summary.track != null)
              PopupMenuButton<String>(
                onSelected: (v) {
                  if (v == 'gate') _moveGate();
                },
                itemBuilder: (_) => const [
                  PopupMenuItem(value: 'gate', child: Text('Move start/finish')),
                ],
              ),
          ],
        ],
      ),
      bottomNavigationBar: _lapSelecting
          ? SafeArea(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
                child: SizedBox(
                  height: 52,
                  child: FilledButton.icon(
                    key: const Key('set-rider-laps'),
                    onPressed: _lapSel.isEmpty || _busy ? null : _assignSelectedLaps,
                    icon: const Icon(Icons.person),
                    label: Text('Set rider for these laps (${_lapSel.length})'),
                  ),
                ),
              ),
            )
          : null,
      body: _body(),
    );
  }

  Widget _body() {
    final r = _ride;
    if (r == null) {
      return _error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator());
    }
    final s = r.summary;
    final lap = r.laps.where((l) => l.idx == _selectedLap).firstOrNull;
    final markers = <MapMarker>[];
    final zone = _fixing && _fix != null ? Zone(entryS: _fix!.start, exitS: _fix!.end) : r.zone;
    if (zone != null) {
      final a = positionAt(r.points, zone.entryS), b = positionAt(r.points, zone.exitS);
      if (a != null) markers.add(MapMarker(a, 'In', Colors.green.shade700, icon: Icons.login));
      if (b != null) markers.add(MapMarker(b, 'Out', Colors.red.shade700, icon: Icons.logout));
    }

    return RefreshIndicator(
      onRefresh: _load,
      child: MaxWidth(
        child: ListView(padding: const EdgeInsets.fromLTRB(12, 4, 12, 32), children: [
          if (_busy) const LinearProgressIndicator(),
          if (s.needsConfirm && r.zone != null) _confirmBanner(r),
          _header(r),
          const SizedBox(height: 8),
          if (s.hasLaps) _stats(r),
          const SizedBox(height: 8),
          RideMap(
            key: ValueKey('map-${s.id}'),
            points: r.points,
            lapStart: _fixing ? null : lap?.startS,
            lapEnd: _fixing ? null : lap?.endS,
            gate: r.gate,
            markers: markers,
          ),
          if (lap != null && !_fixing)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Row(children: [
                Expanded(
                  child: Text('Lap ${lap.idx} on the map',
                      overflow: TextOverflow.ellipsis, style: Theme.of(context).textTheme.bodySmall),
                ),
                Text('slow ', style: Theme.of(context).textTheme.bodySmall),
                for (var i = 0; i <= 4; i++) Container(width: 14, height: 6, color: speedColor(i / 4)),
                Text(' fast', style: Theme.of(context).textTheme.bodySmall),
              ]),
            ),
          const SizedBox(height: 12),
          if (!s.hasLaps)
            Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                'No laps detected. ${fmtKm(s.distanceM)} in ${fmtDuration(s.durationS)}.',
                textAlign: TextAlign.center,
                style: const TextStyle(fontStyle: FontStyle.italic),
              ),
            ),
          ..._lapTable(r),
        ]),
      ),
    );
  }

  Widget _confirmBanner(RideDetail r) {
    final z = r.zone!;
    final dur = r.points.isEmpty ? r.summary.durationS : r.points.last.t;
    return Card(
      key: const Key('confirm-banner'),
      color: const Color(0xFF3A2E10),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            const Icon(Icons.help_outline, color: Colors.amber),
            const SizedBox(width: 8),
            Expanded(
              child: Text('Is this where you joined and left the track?',
                  style: Theme.of(context).textTheme.titleSmall),
            ),
          ]),
          const SizedBox(height: 4),
          Text(
            _fixing
                ? 'Slide the handles until the green "In" and red "Out" markers sit where you joined and left the loop.'
                : 'Joined at ${fmtClock(z.entryS)}, left at ${fmtClock(z.exitS)} (green / red markers on the map). '
                    'Confidence ${(r.confidence * 100).round()} %.',
            style: Theme.of(context).textTheme.bodySmall,
          ),
          if (_fixing) ...[
            RangeSlider(
              key: const Key('zone-slider'),
              min: 0,
              max: dur,
              values: _fix!,
              labels: RangeLabels(fmtClock(_fix!.start), fmtClock(_fix!.end)),
              divisions: dur > 0 ? dur.round().clamp(1, 100000) : null,
              onChanged: (v) => setState(() => _fix = v),
            ),
            Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
              Text('In ${fmtClock(_fix!.start)}', style: const TextStyle(fontFeatures: tabular)),
              Text('Out ${fmtClock(_fix!.end)}', style: const TextStyle(fontFeatures: tabular)),
            ]),
          ],
          const SizedBox(height: 8),
          Row(mainAxisAlignment: MainAxisAlignment.end, children: [
            if (_fixing)
              TextButton(onPressed: () => setState(() => _fixing = false), child: const Text('Cancel'))
            else
              OutlinedButton(
                key: const Key('zone-fix'),
                onPressed: () => setState(() {
                  _fixing = true;
                  _fix = RangeValues(z.entryS.clamp(0, dur), z.exitS.clamp(0, dur));
                }),
                child: const Text('Fix'),
              ),
            const SizedBox(width: 8),
            FilledButton(
              key: const Key('zone-ok'),
              onPressed: _busy
                  ? null
                  : () async {
                      final entry = _fixing ? _fix!.start : z.entryS;
                      final exit = _fixing ? _fix!.end : z.exitS;
                      await _run((api) => api.confirmZone(widget.rideId, entry, exit),
                          done: 'Saved on the track. Next rides here will reuse it.');
                      if (mounted) setState(() => _fixing = false);
                    },
              child: Text(_fixing ? 'Confirm' : 'Looks right'),
            ),
          ]),
        ]),
      ),
    );
  }

  Widget _header(RideDetail r) {
    final s = r.summary;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(12, 8, 4, 8),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(s.track?.label ?? 'no laps detected', style: Theme.of(context).textTheme.titleLarge),
          if (s.track != null)
            Text(humanize(s.track!.type), style: TextStyle(color: muted)),
          const SizedBox(height: 6),
          Wrap(spacing: 4, runSpacing: 4, children: [for (final c in s.riders) RiderChipView.chip(c)]),
          Row(children: [
            Icon(activityIcon(s.activityType), size: 20, color: muted),
            const SizedBox(width: 6),
            Text(humanize(s.activityType)),
            IconButton(
              key: const Key('edit-activity'),
              tooltip: 'Change activity type',
              icon: const Icon(Icons.edit, size: 18),
              onPressed: _busy ? null : _editActivity,
            ),
            const Spacer(),
            Flexible(
              child: Text(
                '${s.source == 'racebox_file' ? 'RaceBox' : 'Garmin .fit'} · ${fmtKm(s.distanceM)} · ${fmtDuration(s.durationS)}',
                style: TextStyle(color: muted, fontSize: 12),
                textAlign: TextAlign.right,
              ),
            ),
            const SizedBox(width: 8),
          ]),
        ]),
      ),
    );
  }

  Widget _stats(RideDetail r) {
    Widget stat(String label, String value, {Color? color, Key? key}) => Expanded(
          child: Card(
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 10, horizontal: 8),
              child: Column(children: [
                FittedBox(
                  child: Text(value,
                      key: key,
                      style: TextStyle(
                          fontSize: 26, fontWeight: FontWeight.bold, fontFeatures: tabular, color: color)),
                ),
                Text(label, style: Theme.of(context).textTheme.bodySmall),
              ]),
            ),
          ),
        );
    return Row(children: [
      stat('Best lap', fmtLap(r.bestLap?.durationS), color: accent, key: const Key('best-lap')),
      const SizedBox(width: 6),
      stat('Theoretical', fmtLap(r.theoreticalBestS)),
      const SizedBox(width: 6),
      stat('Confidence', '${(r.confidence * 100).round()}%',
          color: r.confidence < 0.7 ? Colors.amber : null),
    ]);
  }

  List<Widget> _lapTable(RideDetail r) {
    if (r.laps.isEmpty) return const [];
    final out = <Widget>[];
    final motos = r.motos.isNotEmpty
        ? r.motos
        : [Moto(moto: r.laps.first.moto, startS: r.laps.first.startS, endS: r.laps.last.endS)];
    final seen = <int>{};
    for (final m in motos) {
      final laps = r.laps.where((l) => l.moto == m.moto).toList();
      if (laps.isEmpty) continue;
      seen.addAll(laps.map((l) => l.idx));
      out.add(_motoHeader(m, laps));
      for (final l in laps) {
        out.add(_lapRow(l, r));
      }
    }
    // Laps whose moto is missing from `motos` still show up.
    for (final l in r.laps.where((l) => !seen.contains(l.idx))) {
      out.add(_lapRow(l, r));
    }
    return out;
  }

  Widget _motoHeader(Moto m, List<Lap> laps) => Padding(
        padding: const EdgeInsets.only(top: 12, bottom: 2),
        child: Row(children: [
          Text('Moto ${m.moto}',
              style: Theme.of(context).textTheme.titleMedium?.copyWith(color: accent, fontWeight: FontWeight.bold)),
          const SizedBox(width: 8),
          Expanded(
            child: Text('${fmtClock(m.startS)}–${fmtClock(m.endS)}',
                overflow: TextOverflow.ellipsis,
                style: Theme.of(context).textTheme.bodySmall?.copyWith(fontFeatures: tabular)),
          ),
          if (_lapSelecting)
            TextButton(
              onPressed: () => setState(() {
                final idxs = laps.map((l) => l.idx);
                if (idxs.every(_lapSel.contains)) {
                  _lapSel.removeAll(idxs);
                } else {
                  _lapSel.addAll(idxs);
                }
              }),
              child: const Text('Select moto'),
            )
          else
            TextButton.icon(
              key: Key('moto-rider-${m.moto}'),
              onPressed: _busy ? null : () => _assignMoto(m.moto),
              icon: const Icon(Icons.person, size: 18),
              label: const Text('Whole moto'),
            ),
        ]),
      );

  Widget _lapRow(Lap l, RideDetail r) {
    final greyed = !l.isComplete;
    final isBest = r.bestLap?.idx == l.idx;
    final selected = _lapSelecting ? _lapSel.contains(l.idx) : _selectedLap == l.idx;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final detail = greyed
        ? l.kindLabel
        : l.sectorsS == null
            ? 'sectors: split gate missed'
            : l.sectorsS!.map((s) => s.toStringAsFixed(1)).join(' · ');
    return Opacity(
      key: Key('lap-${l.idx}'),
      opacity: greyed ? 0.45 : 1,
      child: Material(
        color: selected ? accent.withValues(alpha: 0.18) : Colors.transparent,
        borderRadius: BorderRadius.circular(8),
        child: InkWell(
          borderRadius: BorderRadius.circular(8),
          onTap: () => setState(() {
            if (_lapSelecting) {
              if (!_lapSel.remove(l.idx)) _lapSel.add(l.idx);
            } else {
              _selectedLap = l.idx;
            }
          }),
          onLongPress: () => setState(() {
            _lapSelecting = true;
            _lapSel.add(l.idx);
          }),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 52),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 6),
              child: Row(children: [
                SizedBox(
                  width: 34,
                  child: _lapSelecting
                      ? Checkbox(
                          value: _lapSel.contains(l.idx),
                          onChanged: (_) => setState(() {
                            if (!_lapSel.remove(l.idx)) _lapSel.add(l.idx);
                          }),
                        )
                      : Text('${l.idx}', style: TextStyle(color: muted, fontFeatures: tabular)),
                ),
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
                      Text(fmtLap(l.durationS),
                          style: TextStyle(
                            fontSize: 20,
                            fontWeight: FontWeight.bold,
                            fontFeatures: tabular,
                            color: isBest ? accent : null,
                            decoration: greyed ? TextDecoration.lineThrough : null,
                          )),
                      const SizedBox(width: 10),
                      Flexible(
                        child: Text(fmtDelta(l.deltaToBestS),
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontFeatures: tabular,
                              color: isBest ? accent : muted,
                              fontWeight: isBest ? FontWeight.bold : null,
                            )),
                      ),
                    ]),
                    Text(detail,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                            fontSize: 12,
                            color: muted,
                            fontFeatures: tabular,
                            fontStyle: greyed ? FontStyle.italic : null)),
                  ]),
                ),
                RiderChipView.chip(l.rider, dense: true),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}
