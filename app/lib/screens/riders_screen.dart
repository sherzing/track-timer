import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import '../widgets/lap_chart.dart';
import 'ride_screen.dart';

class RidersScreen extends StatefulWidget {
  const RidersScreen({super.key});
  @override
  State<RidersScreen> createState() => _RidersScreenState();
}

class _RidersScreenState extends State<RidersScreen> {
  List<Rider>? _riders;
  Object? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_riders == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final r = await ApiScope.of(context).riders();
      if (mounted) setState(() { _riders = r; _error = null; });
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  Future<void> _edit([Rider? rider]) async {
    final saved = await showDialog<Rider>(context: context, builder: (_) => RiderEditDialog(rider: rider));
    if (saved != null) _load();
  }

  @override
  Widget build(BuildContext context) {
    final riders = _riders;
    return Scaffold(
      appBar: AppBar(title: const Text('Riders')),
      floatingActionButton: FloatingActionButton.extended(
        heroTag: 'fab-add-rider',
        onPressed: () => _edit(),
        icon: const Icon(Icons.person_add),
        label: const Text('Add rider'),
      ),
      body: riders == null
          ? (_error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator()))
          : RefreshIndicator(
              onRefresh: _load,
              child: MaxWidth(
                child: ListView(physics: const AlwaysScrollableScrollPhysics(), children: [
                  for (final r in riders)
                    ListTile(
                      minTileHeight: 64,
                      leading: CircleAvatar(
                        backgroundColor: r.colour,
                        child: Text(r.name.isEmpty ? '?' : r.name[0].toUpperCase(),
                            style: const TextStyle(color: Colors.white, fontWeight: FontWeight.bold)),
                      ),
                      title: Text(r.name),
                      subtitle: Text(r.bike ?? 'no bike set'),
                      trailing: IconButton(tooltip: 'Edit', icon: const Icon(Icons.edit), onPressed: () => _edit(r)),
                      onTap: () => Navigator.of(context)
                          .push(MaterialPageRoute(builder: (_) => RiderDetailScreen(rider: r))),
                    ),
                  const SizedBox(height: 96),
                ]),
              ),
            ),
    );
  }
}

class RiderEditDialog extends StatefulWidget {
  const RiderEditDialog({super.key, this.rider});
  final Rider? rider;
  @override
  State<RiderEditDialog> createState() => _RiderEditDialogState();
}

class _RiderEditDialogState extends State<RiderEditDialog> {
  late final _name = TextEditingController(text: widget.rider?.name ?? '');
  late final _bike = TextEditingController(text: widget.rider?.bike ?? '');
  late String _color = widget.rider?.color ?? riderPalette[1];
  bool _saving = false;

  @override
  void dispose() {
    _name.dispose();
    _bike.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    if (_name.text.trim().isEmpty) return;
    final api = ApiScope.of(context);
    setState(() => _saving = true);
    final bike = _bike.text.trim();
    final r = await guard(
      context,
      () => widget.rider == null
          ? api.createRider(name: _name.text.trim(), color: _color, bike: bike.isEmpty ? null : bike)
          : api.updateRider(widget.rider!.id,
              name: _name.text.trim(), color: _color, bike: bike.isEmpty ? null : bike, clearBike: bike.isEmpty),
    );
    if (!mounted) return;
    setState(() => _saving = false);
    if (r != null) Navigator.pop(context, r);
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text(widget.rider == null ? 'Add rider' : 'Edit rider'),
      content: SingleChildScrollView(
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          TextField(
            key: const Key('rider-name'),
            controller: _name,
            autofocus: widget.rider == null,
            decoration: const InputDecoration(labelText: 'Name'),
          ),
          TextField(
            controller: _bike,
            decoration: const InputDecoration(labelText: 'Bike (optional)'),
          ),
          const SizedBox(height: 16),
          const Text('Colour'),
          const SizedBox(height: 8),
          Wrap(spacing: 4, runSpacing: 4, children: [
            for (final c in riderPalette)
              InkWell(
                customBorder: const CircleBorder(),
                onTap: () => setState(() => _color = c),
                child: SizedBox(
                  width: 48,
                  height: 48,
                  child: Center(
                    child: Container(
                      width: 34,
                      height: 34,
                      decoration: BoxDecoration(
                        color: parseHexColor(c),
                        shape: BoxShape.circle,
                        border: Border.all(color: _color == c ? Colors.white : Colors.transparent, width: 3),
                      ),
                      child: _color == c ? const Icon(Icons.check, color: Colors.white, size: 18) : null,
                    ),
                  ),
                ),
              ),
          ]),
        ]),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
        FilledButton(onPressed: _saving ? null : _save, child: const Text('Save')),
      ],
    );
  }
}

/// Rider history: per track (grouped by venue) the PB, best lap per ride, laps and consistency.
class RiderDetailScreen extends StatefulWidget {
  const RiderDetailScreen({super.key, required this.rider});
  final Rider rider;
  @override
  State<RiderDetailScreen> createState() => _RiderDetailScreenState();
}

class _RiderDetailScreenState extends State<RiderDetailScreen> {
  RiderHistory? _h;
  Object? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_h == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final h = await ApiScope.of(context).riderHistory(widget.rider.id);
      if (mounted) setState(() { _h = h; _error = null; });
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final h = _h;
    return Scaffold(
      appBar: AppBar(
        title: Row(children: [
          CircleAvatar(backgroundColor: widget.rider.colour, radius: 10),
          const SizedBox(width: 10),
          Flexible(child: Text(widget.rider.name, overflow: TextOverflow.ellipsis)),
        ]),
      ),
      body: h == null
          ? (_error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator()))
          : RefreshIndicator(onRefresh: _load, child: MaxWidth(child: _list(h))),
    );
  }

  Widget _list(RiderHistory h) {
    final children = <Widget>[];
    if (h.tracks.isEmpty) {
      children.add(const Padding(
        padding: EdgeInsets.all(32),
        child: Text('No complete laps yet.', textAlign: TextAlign.center),
      ));
    }
    String? venue;
    for (final t in h.tracks) {
      if (t.track.venueName != venue) {
        venue = t.track.venueName;
        children.add(Padding(
          padding: const EdgeInsets.fromLTRB(4, 16, 4, 4),
          child: Text(venue,
              style: Theme.of(context).textTheme.titleMedium?.copyWith(color: accent, fontWeight: FontWeight.bold)),
        ));
      }
      children.add(_TrackHistoryCard(t, color: h.rider.colour));
    }
    return ListView(
      physics: const AlwaysScrollableScrollPhysics(),
      padding: const EdgeInsets.fromLTRB(12, 0, 12, 32),
      children: children,
    );
  }
}

class _TrackHistoryCard extends StatelessWidget {
  const _TrackHistoryCard(this.t, {required this.color});
  final TrackHistory t;
  final Color color;

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final rides = t.rides.reversed.toList(); // newest first in the table
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Row(children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(t.track.label, style: Theme.of(context).textTheme.titleMedium),
                Text('${humanize(t.track.type)} · ${humanize(t.track.kind)}',
                    style: TextStyle(color: muted, fontSize: 12)),
              ]),
            ),
            Column(crossAxisAlignment: CrossAxisAlignment.end, children: [
              Text(fmtLap(t.pbS),
                  style: const TextStyle(
                      fontSize: 26, fontWeight: FontWeight.bold, fontFeatures: tabular, color: accent)),
              Text('PB', style: TextStyle(color: muted, fontSize: 11)),
            ]),
          ]),
          const SizedBox(height: 8),
          SizedBox(
            height: 120,
            width: double.infinity,
            child: CustomPaint(
              painter: LapChartPainter(
                [for (final r in t.rides) if (r.bestS != null) (r.startedAt, r.bestS!)],
                color: color,
                gridColor: muted.withValues(alpha: 0.3),
                labelStyle: TextStyle(color: muted, fontSize: 10),
              ),
            ),
          ),
          const SizedBox(height: 4),
          Row(children: [
            Expanded(flex: 3, child: Text('Ride', style: TextStyle(color: muted, fontSize: 12))),
            Expanded(flex: 3, child: Text('Best', style: TextStyle(color: muted, fontSize: 12))),
            Expanded(flex: 2, child: Text('Laps', style: TextStyle(color: muted, fontSize: 12))),
            Expanded(flex: 2, child: Text('± s', style: TextStyle(color: muted, fontSize: 12))),
          ]),
          for (final r in rides)
            InkWell(
              onTap: () =>
                  Navigator.of(context).push(MaterialPageRoute(builder: (_) => RideScreen(rideId: r.rideId))),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 44),
                child: Row(children: [
                  Expanded(flex: 3, child: Text(fmtShortDate(r.startedAt))),
                  Expanded(
                    flex: 3,
                    child: Text(fmtLap(r.bestS),
                        style: TextStyle(
                          fontFeatures: tabular,
                          fontWeight: FontWeight.bold,
                          color: r.rideId == t.pbRideId ? accent : null,
                        )),
                  ),
                  Expanded(flex: 2, child: Text('${r.completeLaps}', style: const TextStyle(fontFeatures: tabular))),
                  Expanded(
                    flex: 2,
                    child: Text(r.stddevS == null ? '–' : r.stddevS!.toStringAsFixed(2),
                        style: const TextStyle(fontFeatures: tabular)),
                  ),
                ]),
              ),
            ),
        ]),
      ),
    );
  }
}
