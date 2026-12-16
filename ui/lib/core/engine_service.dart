import 'dart:async';
import 'dart:convert';
import 'dart:ffi';

import 'native_engine.dart';

/// Generic driver for every Rust cleanup task. A single poll timer drains the
/// task's NDJSON events and exposes them as decoded maps on a Dart stream.
class EngineService {
  EngineService({NativeEngine? engine}) : _engine = engine ?? NativeEngine.instance;

  static const Duration _pollInterval = Duration(milliseconds: 25);

  final NativeEngine _engine;
  Pointer<Void>? _handle;
  Timer? _pollTimer;
  String? _activeTask;
  final _events = StreamController<Map<String, dynamic>>.broadcast();

  Stream<Map<String, dynamic>> get events => _events.stream;

  String get engineVersion => _engine.version;

  String get defaultScanRoot => _engine.defaultScanRoot;

  bool get isRunning => _pollTimer?.isActive ?? false;

  /// Starts [taskId] with the given JSON request. Returns 0 on success.
  int start(String taskId, Map<String, dynamic> request) {
    final handle = _handle ??= _engine.createEngine();
    _pollTimer?.cancel();
    final code = _engine.startEngine(handle, taskId, jsonEncode(request));
    if (code != 0) {
      _events.add({
        'type': 'error',
        'message': code == 2 ? '任务正忙，请稍候再试' : '无法启动任务 $taskId（错误码 $code）',
      });
      return code;
    }
    _activeTask = taskId;
    _pollTimer = Timer.periodic(_pollInterval, (_) => _pump(handle, taskId));
    return 0;
  }

  void cancel() {
    final handle = _handle;
    final task = _activeTask;
    if (handle != null && task != null) _engine.cancelEngine(handle, task);
  }

  void _pump(Pointer<Void> handle, String taskId) {
    final text = _engine.pollEngine(handle, taskId);
    if (text.isEmpty) return;
    var terminal = false;
    for (final line in text.split('\n')) {
      if (line.isEmpty) continue;
      final dynamic decoded;
      try {
        decoded = jsonDecode(line);
      } catch (_) {
        continue;
      }
      if (decoded is! Map<String, dynamic>) continue;
      _events.add(decoded);
      final type = decoded['type'];
      if (type == 'done' || type == 'cancelled' || type == 'error') terminal = true;
    }
    if (terminal) {
      _pollTimer?.cancel();
      _pollTimer = null;
      final tail = _engine.pollEngine(handle, taskId);
      if (tail.isNotEmpty) {
        for (final line in tail.split('\n')) {
          if (line.isEmpty) continue;
          try {
            final dynamic decoded = jsonDecode(line);
            if (decoded is Map<String, dynamic>) _events.add(decoded);
          } catch (_) {}
        }
      }
    }
  }

  void dispose() {
    _pollTimer?.cancel();
    _pollTimer = null;
    final handle = _handle;
    if (handle != null) {
      final task = _activeTask;
      if (task != null) _engine.cancelEngine(handle, task);
      Future<void>.delayed(const Duration(milliseconds: 400), () => _engine.destroyEngine(handle));
      _handle = null;
    }
    _events.close();
  }
}
