import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});
  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  Settings? _settings;
  Health? _health;
  Object? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_settings == null && _error == null) _load();
  }

  Future<void> _load() async {
    final api = ApiScope.of(context);
    try {
      final s = await api.settings();
      if (mounted) setState(() { _settings = s; _error = null; });
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
    try {
      final h = await api.health();
      if (mounted) setState(() => _health = h);
    } catch (_) {
      // health is informational only
    }
  }

  Future<void> _pickWearer() async {
    final r = await pickRider(context, title: 'Watch is with …', selectedId: _settings?.watchWearer?.id);
    if (r == null || !mounted) return;
    final api = ApiScope.of(context);
    final s = await guard(context, () => api.updateSettings(watchWearerId: r.id));
    if (s != null && mounted) {
      setState(() => _settings = s);
      showInfo(context, 'New Garmin rides go to ${r.name}');
    }
  }

  Future<void> _pickOwner() async {
    final r = await pickRider(context, title: 'Owner of the watch', selectedId: _settings?.owner?.id);
    if (r == null || !mounted) return;
    final api = ApiScope.of(context);
    final s = await guard(context, () => api.updateSettings(ownerId: r.id));
    if (s != null && mounted) setState(() => _settings = s);
  }

  Future<void> _logout() async {
    final api = ApiScope.of(context);
    await guard(context, api.logout);
  }

  @override
  Widget build(BuildContext context) {
    final s = _settings;
    final h = _health;
    return Scaffold(
      appBar: AppBar(title: const Text('Settings')),
      body: s == null
          ? (_error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator()))
          : MaxWidth(
              child: ListView(children: [
                if (h != null && h.integrity != 'ok')
                  Card(
                    color: Colors.red.shade900,
                    child: ListTile(
                      leading: const Icon(Icons.warning, color: Colors.white),
                      title: const Text('Data integrity problem', style: TextStyle(color: Colors.white)),
                      subtitle: Text(h.integrityMessage ?? 'The daily check found a mismatch.',
                          style: const TextStyle(color: Colors.white)),
                    ),
                  ),
                ListTile(
                  key: const Key('watch-wearer'),
                  minTileHeight: 64,
                  leading: const Icon(Icons.watch),
                  title: const Text('Watch is with …'),
                  subtitle: const Text('New Garmin rides go to this rider'),
                  trailing: s.watchWearer == null ? const Text('nobody') : RiderChipView.chip(s.watchWearer!),
                  onTap: _pickWearer,
                ),
                ListTile(
                  minTileHeight: 64,
                  leading: const Icon(Icons.person),
                  title: const Text('Owner'),
                  subtitle: const Text('Whose watch it is'),
                  trailing: s.owner == null ? const Text('not set') : RiderChipView.chip(s.owner!),
                  onTap: _pickOwner,
                ),
                if (s.owner != null && s.watchWearer != null && s.owner!.id != s.watchWearer!.id)
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: TextButton(
                        onPressed: () async {
                          final api = ApiScope.of(context);
                          final r = await guard(context, () => api.updateSettings(watchWearerId: s.owner!.id));
                          if (r != null && mounted) setState(() => _settings = r);
                        },
                        child: Text('Watch is back with ${s.owner!.name}'),
                      ),
                    ),
                  ),
                const Divider(),
                ListTile(
                  minTileHeight: 64,
                  leading: const Icon(Icons.delete_outline),
                  title: const Text('Trash'),
                  subtitle: const Text('Deleted rides, kept until you empty the trash'),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: () => Navigator.of(context).push(MaterialPageRoute(builder: (_) => const TrashScreen())),
                ),
                const Divider(),
                ListTile(
                  minTileHeight: 64,
                  leading: Icon(h == null ? Icons.help_outline : Icons.verified, color: h?.integrity == 'ok' ? Colors.green : null),
                  title: const Text('Data check'),
                  subtitle: Text(h == null ? 'unknown' : h.integrity == 'ok' ? 'OK' : 'problem'),
                ),
                ListTile(
                  minTileHeight: 64,
                  leading: const Icon(Icons.logout),
                  title: const Text('Log out'),
                  onTap: _logout,
                ),
              ]),
            ),
    );
  }
}

class TrashScreen extends StatefulWidget {
  const TrashScreen({super.key});
  @override
  State<TrashScreen> createState() => _TrashScreenState();
}

class _TrashScreenState extends State<TrashScreen> {
  List<RideSummary>? _rides;
  Object? _error;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_rides == null && _error == null) _load();
  }

  Future<void> _load() async {
    try {
      final r = await ApiScope.of(context).trash();
      if (mounted) setState(() { _rides = r; _error = null; });
    } catch (e) {
      if (mounted) setState(() => _error = e);
    }
  }

  Future<void> _restore(RideSummary r) async {
    final api = ApiScope.of(context);
    final ok = await guard(context, () => api.restore(r.id));
    if (ok != null && mounted) {
      showInfo(context, 'Ride restored');
      _load();
    }
  }

  Future<void> _empty() async {
    final n = _rides?.length ?? 0;
    final ok = await confirm(
      context,
      'Empty trash?',
      'This deletes $n ride(s) and their original files for good. This cannot be undone.',
      ok: 'Delete forever',
      danger: true,
    );
    if (!ok || !mounted) return;
    final api = ApiScope.of(context);
    final deleted = await guard(context, api.emptyTrash);
    if (deleted != null && mounted) {
      showInfo(context, '$deleted ride(s) deleted for good');
      _load();
    }
  }

  @override
  Widget build(BuildContext context) {
    final rides = _rides;
    return Scaffold(
      appBar: AppBar(title: const Text('Trash'), actions: [
        if (rides != null && rides.isNotEmpty)
          TextButton(onPressed: _empty, child: const Text('Empty trash')),
      ]),
      body: rides == null
          ? (_error != null ? ErrorView(_error!, onRetry: _load) : const Center(child: CircularProgressIndicator()))
          : MaxWidth(
              child: rides.isEmpty
                  ? const Center(child: Text('The trash is empty.'))
                  : ListView(children: [
                      for (final r in rides)
                        ListTile(
                          minTileHeight: 64,
                          leading: Icon(activityIcon(r.activityType)),
                          title: Text(r.track?.label ?? 'no laps detected'),
                          subtitle: Text('${fmtDay(r.startedAt)} ${fmtTime(r.startedAt)} · ${r.defaultRider?.name ?? 'no rider'}'),
                          trailing: TextButton(onPressed: () => _restore(r), child: const Text('Restore')),
                        ),
                    ]),
            ),
    );
  }
}
