import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import 'gate_editor_screen.dart';

class TracksScreen extends StatefulWidget {
  const TracksScreen({super.key});
  @override
  State<TracksScreen> createState() => _TracksScreenState();
}

class _TracksScreenState extends State<TracksScreen> {
  List<Track>? _tracks;
  Object? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_tracks == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final t = await ApiScope.of(context).tracks();
      if (mounted) setState(() { _tracks = t; _error = null; });
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  Future<void> _edit(Track t) async {
    final changed = await showModalBottomSheet<bool>(
      context: context,
      isScrollControlled: true,
      showDragHandle: true,
      builder: (_) => _TrackEditSheet(track: t),
    );
    if (changed == true) _load();
  }

  @override
  Widget build(BuildContext context) {
    final tracks = _tracks;
    return Scaffold(
      appBar: AppBar(title: const Text('Tracks')),
      body: tracks == null
          ? (_error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator()))
          : RefreshIndicator(onRefresh: _load, child: MaxWidth(child: _list(tracks))),
    );
  }

  Widget _list(List<Track> tracks) {
    // Group by venue; inside a venue newest activity first.
    final byVenue = <String, List<Track>>{};
    for (final t in tracks) {
      byVenue.putIfAbsent(t.venueName, () => []).add(t);
    }
    DateTime last(Track t) => t.lastRide ?? DateTime.fromMillisecondsSinceEpoch(0);
    for (final l in byVenue.values) {
      l.sort((a, b) => last(b).compareTo(last(a)));
    }
    final venues = byVenue.keys.toList()
      ..sort((a, b) => last(byVenue[b]!.first).compareTo(last(byVenue[a]!.first)));
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return ListView(physics: const AlwaysScrollableScrollPhysics(), children: [
      if (tracks.isEmpty)
        const Padding(
          padding: EdgeInsets.all(32),
          child: Text('No tracks yet. They are detected from your first rides.', textAlign: TextAlign.center),
        ),
      for (final v in venues) ...[
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 18, 16, 4),
          child: Text(v,
              style: Theme.of(context).textTheme.titleSmall?.copyWith(color: accent, fontWeight: FontWeight.bold)),
        ),
        for (final t in byVenue[v]!)
          ListTile(
            key: Key('track-${t.id}'),
            minTileHeight: 64,
            title: Text(t.label),
            subtitle: Text(
              '${humanize(t.type)} · ${humanize(t.kind)} · ${t.rideCount} ride${t.rideCount == 1 ? '' : 's'}'
              '${t.lastRide == null ? '' : ' · last ${fmtShortDate(t.lastRide!)}'}'
              '${t.zoneConfirmed ? '' : ' · zone not confirmed'}',
              style: TextStyle(color: muted),
            ),
            trailing: const Icon(Icons.edit),
            onTap: () => _edit(t),
          ),
      ],
      const SizedBox(height: 32),
    ]);
  }
}

class _TrackEditSheet extends StatefulWidget {
  const _TrackEditSheet({required this.track});
  final Track track;
  @override
  State<_TrackEditSheet> createState() => _TrackEditSheetState();
}

class _TrackEditSheetState extends State<_TrackEditSheet> {
  late final _label = TextEditingController(text: widget.track.label);
  late String _type = widget.track.type;
  late String _kind = widget.track.kind;
  bool _saving = false;

  @override
  void dispose() {
    _label.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final t = widget.track;
    final api = ApiScope.of(context);
    setState(() => _saving = true);
    final label = _label.text.trim();
    final r = await guard(
      context,
      () => api.updateTrack(
        t.id,
        label: label.isNotEmpty && label != t.label ? label : null,
        type: _type != t.type ? _type : null,
        kind: _kind != t.kind ? _kind : null,
      ),
    );
    if (!mounted) return;
    setState(() => _saving = false);
    if (r != null) Navigator.pop(context, true);
  }

  @override
  Widget build(BuildContext context) {
    final t = widget.track;
    return Padding(
      padding: EdgeInsets.fromLTRB(16, 0, 16, 16 + MediaQuery.viewInsetsOf(context).bottom),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text('${t.venueName} · ${(t.lengthM).round()} m', style: Theme.of(context).textTheme.bodySmall),
        const SizedBox(height: 8),
        TextField(controller: _label, decoration: const InputDecoration(labelText: 'Label')),
        const SizedBox(height: 12),
        DropdownButtonFormField<String>(
          initialValue: trackTypes.contains(_type) ? _type : 'other',
          decoration: const InputDecoration(labelText: 'Type'),
          items: [for (final v in trackTypes) DropdownMenuItem(value: v, child: Text(humanize(v)))],
          onChanged: (v) => setState(() => _type = v!),
        ),
        const SizedBox(height: 12),
        DropdownButtonFormField<String>(
          initialValue: trackKinds.contains(_kind) ? _kind : 'permanent',
          decoration: const InputDecoration(labelText: 'Kind'),
          items: [for (final v in trackKinds) DropdownMenuItem(value: v, child: Text(humanize(v)))],
          onChanged: (v) => setState(() => _kind = v!),
        ),
        const SizedBox(height: 16),
        Row(children: [
          if (t.gate != null)
            TextButton.icon(
              onPressed: () async {
                final nav = Navigator.of(context);
                final saved = await nav.push<bool>(MaterialPageRoute(
                  builder: (_) => GateEditorScreen(trackId: t.id, trackLabel: t.label, gate: t.gate),
                ));
                if (saved == true) nav.pop(true);
              },
              icon: const Icon(Icons.flag),
              label: const Text('Move start/finish'),
            ),
          const Spacer(),
          SizedBox(
            height: 48,
            child: FilledButton(onPressed: _saving ? null : _save, child: const Text('Save')),
          ),
        ]),
      ]),
    );
  }
}
