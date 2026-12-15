import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import 'ride_screen.dart';
import 'upload_screen.dart';

/// Home: rides grouped by day, newest first, with multi-select to set the rider.
class RidesScreen extends StatefulWidget {
  const RidesScreen({super.key});
  @override
  State<RidesScreen> createState() => _RidesScreenState();
}

class _RidesScreenState extends State<RidesScreen> {
  List<RideSummary>? _rides;
  Object? _error;
  bool _selecting = false;
  final Set<int> _selected = {};
  bool _busy = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_rides == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final r = await ApiScope.of(context).rides();
      if (mounted) {
        setState(() {
          _rides = r;
          _error = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  void _toggle(int id) => setState(() {
        if (!_selected.remove(id)) _selected.add(id);
      });

  void _exitSelect() => setState(() {
        _selecting = false;
        _selected.clear();
      });

  Future<void> _setRider() async {
    final rider = await pickRider(context, title: 'Set rider for ${_selected.length} ride(s)');
    if (rider == null || !mounted) return;
    setState(() => _busy = true);
    final ids = _rides!.where((r) => _selected.contains(r.id)).map((r) => r.id).toList();
    final api = ApiScope.of(context);
    final updated = await guard(context, () => api.assignRides(ids, rider.id));
    if (!mounted) return;
    setState(() => _busy = false);
    if (updated == null) return;
    final byId = {for (final r in updated) r.id: r};
    setState(() {
      _rides = [for (final r in _rides!) byId[r.id] ?? r];
      _selecting = false;
      _selected.clear();
    });
    showInfo(context, '${updated.length} ride(s) set to ${rider.name}');
  }

  Future<void> _open(RideSummary r) async {
    await Navigator.of(context).push(MaterialPageRoute(builder: (_) => RideScreen(rideId: r.id)));
    if (mounted) _load();
  }

  Future<void> _upload() async {
    await Navigator.of(context).push(MaterialPageRoute(builder: (_) => const UploadScreen()));
    if (mounted) _load();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        leading: _selecting
            ? IconButton(tooltip: 'Cancel selection', icon: const Icon(Icons.close), onPressed: _exitSelect)
            : null,
        title: Text(_selecting ? '${_selected.length} selected' : 'Rides'),
        actions: [
          if (!_selecting)
            IconButton(
              key: const Key('select-rides'),
              tooltip: 'Select rides',
              icon: const Icon(Icons.checklist),
              onPressed: () => setState(() => _selecting = true),
            ),
          if (!_selecting)
            IconButton(tooltip: 'Upload', icon: const Icon(Icons.upload_file), onPressed: _upload),
        ],
      ),
      floatingActionButton: _selecting
          ? null
          : FloatingActionButton.extended(
              heroTag: 'fab-upload',
              onPressed: _upload,
              icon: const Icon(Icons.upload),
              label: const Text('Upload'),
            ),
      bottomNavigationBar: _selecting
          ? SafeArea(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
                child: SizedBox(
                  height: 52,
                  child: FilledButton.icon(
                    key: const Key('set-rider-rides'),
                    onPressed: _selected.isEmpty || _busy ? null : _setRider,
                    icon: const Icon(Icons.person),
                    label: Text('Set rider (${_selected.length})'),
                  ),
                ),
              ),
            )
          : null,
      body: _body(),
    );
  }

  Widget _body() {
    if (_error != null && _rides == null) return ErrorView(_error!, onRetry: _load);
    final rides = _rides;
    if (rides == null) return const Center(child: CircularProgressIndicator());

    final children = <Widget>[];
    if (rides.isEmpty) {
      children.add(const Padding(
        padding: EdgeInsets.all(32),
        child: Text('No rides yet. Tap Upload to add a .fit or RaceBox .csv file.', textAlign: TextAlign.center),
      ));
    }
    String? day;
    for (final r in rides) {
      final d = fmtDay(r.startedAt);
      if (d != day) {
        day = d;
        children.add(Padding(
          padding: const EdgeInsets.fromLTRB(16, 18, 16, 6),
          child: Text(d,
              style: Theme.of(context).textTheme.titleSmall?.copyWith(color: accent, fontWeight: FontWeight.bold)),
        ));
      }
      children.add(_RideRow(
        ride: r,
        selecting: _selecting,
        selected: _selected.contains(r.id),
        onTap: () => _selecting ? _toggle(r.id) : _open(r),
        onLongPress: () => setState(() {
          _selecting = true;
          _selected.add(r.id);
        }),
      ));
    }
    children.add(const SizedBox(height: 96));
    return RefreshIndicator(
      onRefresh: _load,
      child: MaxWidth(
        child: ListView(physics: const AlwaysScrollableScrollPhysics(), children: children),
      ),
    );
  }
}

class _RideRow extends StatelessWidget {
  const _RideRow({
    required this.ride,
    required this.selecting,
    required this.selected,
    required this.onTap,
    required this.onLongPress,
  });
  final RideSummary ride;
  final bool selecting;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onLongPress;

  @override
  Widget build(BuildContext context) {
    final r = ride;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return Material(
      color: selected ? accent.withValues(alpha: 0.18) : Colors.transparent,
      child: InkWell(
        key: Key('ride-${r.id}'),
        onTap: onTap,
        onLongPress: onLongPress,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 64),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(children: [
              SizedBox(
                width: 44,
                child: selecting
                    ? Checkbox(value: selected, onChanged: (_) => onTap())
                    : Icon(activityIcon(r.activityType), color: muted),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Text(fmtTime(r.startedAt),
                        style: const TextStyle(fontWeight: FontWeight.w600, fontFeatures: tabular)),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        r.track?.label ?? 'no laps detected',
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontStyle: r.track == null ? FontStyle.italic : null,
                          color: r.track == null ? muted : null,
                        ),
                      ),
                    ),
                  ]),
                  const SizedBox(height: 4),
                  Wrap(spacing: 4, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
                    for (final c in r.riders) RiderChipView.chip(c, dense: true),
                    if (r.needsConfirm)
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                        decoration: BoxDecoration(
                          border: Border.all(color: Colors.amber),
                          borderRadius: BorderRadius.circular(12),
                        ),
                        child: const Text('check',
                            style: TextStyle(color: Colors.amber, fontSize: 11, fontWeight: FontWeight.w600)),
                      ),
                    Text(
                      r.hasLaps ? '${r.lapCount} laps' : '${fmtKm(r.distanceM)} · ${fmtDuration(r.durationS)}',
                      style: TextStyle(color: muted, fontSize: 12),
                    ),
                  ]),
                ]),
              ),
              if (r.bestLapS != null)
                Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
                  Text(fmtLap(r.bestLapS),
                      style: const TextStyle(fontSize: 20, fontWeight: FontWeight.bold, fontFeatures: tabular)),
                  Text('best', style: TextStyle(color: muted, fontSize: 11)),
                ]),
            ]),
          ),
        ),
      ),
    );
  }
}
