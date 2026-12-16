import 'dart:async';

import '../models/scan_models.dart';
import 'engine_service.dart';

/// Scanner-specific facade over [EngineService] (`directory_scan` task).
class ScannerService {
  ScannerService({EngineService? engine}) : _engine = engine ?? EngineService() {
    _subscription = _engine.events.listen(_onEvent);
  }

  final EngineService _engine;
  late final StreamSubscription<Map<String, dynamic>> _subscription;
  final _events = StreamController<ScanEvent>.broadcast();

  Stream<ScanEvent> get events => _events.stream;

  String get engineVersion => _engine.engineVersion;

  String get defaultScanRoot => _engine.defaultScanRoot;

  bool get isRunning => _engine.isRunning;

  /// Starts a scan. Returns 0 on success, non-zero when the engine is busy.
  int start(String root, {int workers = 0, int maxDepth = 32}) {
    return _engine.start('directory_scan', {'root': root, 'workers': workers, 'max_depth': maxDepth});
  }

  void cancel() => _engine.cancel();

  void _onEvent(Map<String, dynamic> e) {
    switch (e['type']) {
      case 'progress':
        _events.add(ScanProgressEvent(ScanProgress(
          files: (e['files'] as num?)?.toInt() ?? 0,
          dirs: (e['dirs'] as num?)?.toInt() ?? 0,
          bytes: (e['bytes'] as num?)?.toInt() ?? 0,
          current: e['current'] as String? ?? '',
        )));
        break;
      case 'done':
        final rootJson = e['root'];
        final root = rootJson is Map<String, dynamic> ? ScanNode.fromJson(rootJson) : null;
        if (root != null) {
          _events.add(ScanDoneEvent(
            root: root,
            summary: ScanSummary(
              elapsedMs: (e['elapsed_ms'] as num?)?.toInt() ?? 0,
              files: (e['files'] as num?)?.toInt() ?? 0,
              dirs: (e['dirs'] as num?)?.toInt() ?? 0,
              bytes: (e['bytes'] as num?)?.toInt() ?? 0,
              errors: (e['errors'] as num?)?.toInt() ?? 0,
              truncated: e['truncated'] == true,
            ),
          ));
        }
        break;
      case 'cancelled':
        _events.add(ScanCancelledEvent(
          elapsedMs: (e['elapsed_ms'] as num?)?.toInt() ?? 0,
          files: (e['files'] as num?)?.toInt() ?? 0,
          dirs: (e['dirs'] as num?)?.toInt() ?? 0,
          bytes: (e['bytes'] as num?)?.toInt() ?? 0,
        ));
        break;
      case 'error':
        _events.add(ScanErrorEvent(e['message'] as String? ?? '未知错误'));
        break;
    }
  }

  void dispose() {
    _subscription.cancel();
    _engine.dispose();
    _events.close();
  }
}
