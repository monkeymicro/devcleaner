import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

typedef _VersionNative = Pointer<Utf8> Function();
typedef _DefaultRootNative = Pointer<Utf8> Function();
typedef _CreateNative = Pointer<Void> Function();

typedef _DestroyNative = Void Function(Pointer<Void>);
typedef _DestroyDart = void Function(Pointer<Void>);

typedef _StartNative = Int32 Function(Pointer<Void> engine, Pointer<Utf8> taskId, Pointer<Utf8> requestJson);
typedef _StartDart = int Function(Pointer<Void> engine, Pointer<Utf8> taskId, Pointer<Utf8> requestJson);

typedef _CancelNative = Int32 Function(Pointer<Void> engine, Pointer<Utf8> taskId);
typedef _CancelDart = int Function(Pointer<Void> engine, Pointer<Utf8> taskId);

typedef _RunningNative = Int32 Function(Pointer<Void> engine, Pointer<Utf8> taskId);
typedef _RunningDart = int Function(Pointer<Void> engine, Pointer<Utf8> taskId);

typedef _PollNative = Pointer<Utf8> Function(Pointer<Void> engine, Pointer<Utf8> taskId);
typedef _PollDart = Pointer<Utf8> Function(Pointer<Void> engine, Pointer<Utf8> taskId);

typedef _FreeNative = Void Function(Pointer<Utf8>);
typedef _FreeDart = void Function(Pointer<Utf8>);

typedef _LogPathNative = Pointer<Utf8> Function();
typedef _ListDrivesNative = Pointer<Utf8> Function();

/// Thin `dart:ffi` bindings over the Rust `devcleaner_core` cdylib.
class NativeEngine {
  NativeEngine._(DynamicLibrary lib)
      : _version = lib.lookupFunction<_VersionNative, _VersionNative>('dc_version'),
        _defaultRoot = lib.lookupFunction<_DefaultRootNative, _DefaultRootNative>('dc_default_scan_root'),
        _create = lib.lookupFunction<_CreateNative, _CreateNative>('dc_engine_create'),
        _destroy = lib.lookupFunction<_DestroyNative, _DestroyDart>('dc_engine_destroy'),
        _start = lib.lookupFunction<_StartNative, _StartDart>('dc_engine_start'),
        _cancel = lib.lookupFunction<_CancelNative, _CancelDart>('dc_engine_cancel'),
        _running = lib.lookupFunction<_RunningNative, _RunningDart>('dc_engine_running'),
        _poll = lib.lookupFunction<_PollNative, _PollDart>('dc_engine_poll'),
        _free = lib.lookupFunction<_FreeNative, _FreeDart>('dc_free'),
        _logPath = lib.lookupFunction<_LogPathNative, _LogPathNative>('dc_operation_log_path'),
        _listDrives = lib.lookupFunction<_ListDrivesNative, _ListDrivesNative>('dc_list_drives');

  final _VersionNative _version;
  final _DefaultRootNative _defaultRoot;
  final _CreateNative _create;
  final _DestroyDart _destroy;
  final _StartDart _start;
  final _CancelDart _cancel;
  final _RunningDart _running;
  final _PollDart _poll;
  final _FreeDart _free;
  final _LogPathNative _logPath;
  final _ListDrivesNative _listDrives;

  static NativeEngine? _instance;

  static NativeEngine get instance => _instance ??= NativeEngine._(_openLibrary());

  static DynamicLibrary _openLibrary() {
    final override = Platform.environment['DEVCLEANER_CORE_LIB'];
    if (override != null && override.isNotEmpty) {
      return DynamicLibrary.open(override);
    }
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    if (Platform.isWindows) {
      final candidates = [
        '$exeDir\\devcleaner_core.dll',
        // Dev/test convenience: cargo build output relative to the ui/ folder.
        '${Directory.current.path}\\..\\core\\target\\release\\devcleaner_core.dll',
      ];
      for (final candidate in candidates) {
        if (File(candidate).existsSync()) return DynamicLibrary.open(candidate);
      }
      return DynamicLibrary.open('devcleaner_core.dll');
    }
    if (Platform.isLinux) {
      final candidates = [
        '$exeDir/lib/libdevcleaner_core.so',
        '$exeDir/libdevcleaner_core.so',
        '${Directory.current.path}/../core/target/release/libdevcleaner_core.so',
      ];
      for (final candidate in candidates) {
        if (File(candidate).existsSync()) return DynamicLibrary.open(candidate);
      }
      return DynamicLibrary.open('libdevcleaner_core.so');
    }
    throw UnsupportedError('DevCleaner 仅支持 Windows 与 Linux 桌面端');
  }

  /// Locates the JSON rules directory next to the repo or the bundled exe.
  static String? findRulesDir() {
    final envDir = Platform.environment['DEVCLEANER_RULES_DIR'];
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    final current = Directory.current.path;
    final candidates = [
      if (envDir != null && envDir.isNotEmpty) envDir,
      '$current/rules',
      '$current/../rules',
      '$exeDir/rules',
      '$exeDir/../rules',
      '$exeDir/../../rules',
    ];
    for (final candidate in candidates) {
      final dir = Directory(candidate);
      if (dir.existsSync()) return dir.absolute.path;
    }
    return null;
  }

  String get version => _version().toDartString();

  String get defaultScanRoot => _defaultRoot().toDartString();

  String get operationLogPath => _logPath().toDartString();

  /// JSON array describing mounted drives / filesystems.
  String listDrivesJson() {
    final ptr = _listDrives();
    if (ptr == nullptr) return '[]';
    try {
      return ptr.toDartString();
    } finally {
      _free(ptr);
    }
  }

  Pointer<Void> createEngine() => _create();

  void destroyEngine(Pointer<Void> engine) => _destroy(engine);

  int startEngine(Pointer<Void> engine, String taskId, String requestJson) {
    final taskPtr = taskId.toNativeUtf8();
    final reqPtr = requestJson.toNativeUtf8();
    try {
      return _start(engine, taskPtr, reqPtr);
    } finally {
      malloc.free(taskPtr);
      malloc.free(reqPtr);
    }
  }

  void cancelEngine(Pointer<Void> engine, String taskId) {
    final taskPtr = taskId.toNativeUtf8();
    try {
      _cancel(engine, taskPtr);
    } finally {
      malloc.free(taskPtr);
    }
  }

  bool isRunning(Pointer<Void> engine, String taskId) {
    final taskPtr = taskId.toNativeUtf8();
    try {
      return _running(engine, taskPtr) != 0;
    } finally {
      malloc.free(taskPtr);
    }
  }

  /// Drains queued NDJSON event lines for `taskId` (empty string when idle).
  String pollEngine(Pointer<Void> engine, String taskId) {
    final taskPtr = taskId.toNativeUtf8();
    try {
      final ptr = _poll(engine, taskPtr);
      if (ptr == nullptr) return '';
      try {
        return ptr.toDartString();
      } finally {
        _free(ptr);
      }
    } finally {
      malloc.free(taskPtr);
    }
  }
}
