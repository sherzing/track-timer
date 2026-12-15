import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';

import '../api/api.dart';
import '../widgets/common.dart';
import 'ride_screen.dart';

typedef FilePick = Future<List<UploadFile>> Function();

/// Opens the browser file picker for .fit / .csv files and reads their bytes.
Future<List<UploadFile>> pickUploadFiles() async {
  final files = await FilePicker.pickFiles(type: FileType.custom, allowedExtensions: const ['fit', 'csv']);
  return [for (final f in files) UploadFile(f.name, await f.readAsBytes())];
}

class UploadScreen extends StatefulWidget {
  const UploadScreen({super.key, this.pick = pickUploadFiles});
  final FilePick pick;
  @override
  State<UploadScreen> createState() => _UploadScreenState();
}

class _UploadScreenState extends State<UploadScreen> {
  List<String> _pending = [];
  List<UploadResult>? _results;
  Object? _error;
  bool _busy = false;

  Future<void> _pickAndUpload() async {
    List<UploadFile> files;
    try {
      files = await widget.pick();
    } catch (e) {
      setState(() => _error = 'Could not read the files: $e');
      return;
    }
    if (files.isEmpty || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _results = null;
      _pending = [for (final f in files) f.name];
    });
    try {
      final res = await ApiScope.of(context).upload(files);
      if (mounted) setState(() => _results = res);
    } catch (e) {
      if (mounted) setState(() => _error = e);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final results = _results;
    return Scaffold(
      appBar: AppBar(title: const Text('Upload rides')),
      body: MaxWidth(
        child: ListView(padding: const EdgeInsets.all(16), children: [
          const Text('Garmin .fit files or RaceBox .csv exports. You can pick several at once; '
              'files already imported are skipped.'),
          const SizedBox(height: 16),
          SizedBox(
            height: 56,
            child: FilledButton.icon(
              key: const Key('pick-files'),
              onPressed: _busy ? null : _pickAndUpload,
              icon: const Icon(Icons.folder_open),
              label: Text(_busy ? 'Uploading ${_pending.length} file(s)…' : 'Choose files'),
            ),
          ),
          if (_busy) const Padding(padding: EdgeInsets.only(top: 16), child: LinearProgressIndicator()),
          if (_error != null)
            Card(
              color: Colors.red.shade900,
              child: ListTile(
                leading: const Icon(Icons.error, color: Colors.white),
                title: const Text('Upload failed', style: TextStyle(color: Colors.white)),
                subtitle: Text(
                  '${_error is ApiException ? (_error as ApiException).message : _error}'
                  '${_pending.isEmpty ? '' : '\nFiles: ${_pending.join(', ')}'}',
                  style: const TextStyle(color: Colors.white),
                ),
              ),
            ),
          if (results != null) ...[
            const SizedBox(height: 16),
            Text(_summary(results), style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 8),
            for (final r in results) _ResultTile(r),
          ],
        ]),
      ),
    );
  }

  String _summary(List<UploadResult> r) {
    int n(String s) => r.where((x) => x.status == s).length;
    return '${n('imported')} imported · ${n('duplicate')} duplicate · ${n('error')} error';
  }
}

class _ResultTile extends StatelessWidget {
  const _ResultTile(this.r);
  final UploadResult r;

  @override
  Widget build(BuildContext context) {
    final (icon, color, label) = switch (r.status) {
      'imported' => (Icons.check_circle, Colors.green, 'imported'),
      'duplicate' => (Icons.content_copy, Colors.amber, 'duplicate'),
      _ => (Icons.error, Colors.redAccent, 'error'),
    };
    return Card(
      child: ListTile(
        key: Key('upload-${r.filename}'),
        minTileHeight: 56,
        leading: Icon(icon, color: color),
        title: Text(r.filename, overflow: TextOverflow.ellipsis),
        subtitle: Text([label, if (r.message != null) r.message!].join(' — '),
            style: TextStyle(color: r.status == 'error' ? Colors.redAccent : null)),
        trailing: r.rideId != null && r.status != 'error' ? const Icon(Icons.chevron_right) : null,
        onTap: r.rideId == null
            ? null
            : () => Navigator.of(context).push(MaterialPageRoute(builder: (_) => RideScreen(rideId: r.rideId!))),
      ),
    );
  }
}
