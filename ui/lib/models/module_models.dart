// Models for the phase-2 cleanup modules.

class DevCacheItem {
  const DevCacheItem({
    required this.id,
    required this.name,
    required this.description,
    required this.note,
    required this.path,
    required this.exists,
    required this.files,
    required this.bytes,
    required this.source,
    required this.cleanCommand,
  });

  final String id;
  final String name;
  final String description;
  final String note;
  final String? path;
  final bool exists;
  final int files;
  final int bytes;
  final String source; // command | fallback | missing
  final List<String>? cleanCommand;

  factory DevCacheItem.fromJson(Map<String, dynamic> json) {
    final cmd = json['clean_command'];
    return DevCacheItem(
      id: json['id'] as String? ?? '',
      name: json['name'] as String? ?? '',
      description: json['description'] as String? ?? '',
      note: json['note'] as String? ?? '',
      path: json['path'] as String?,
      exists: json['exists'] as bool? ?? false,
      files: (json['files'] as num?)?.toInt() ?? 0,
      bytes: (json['bytes'] as num?)?.toInt() ?? 0,
      source: json['source'] as String? ?? 'missing',
      cleanCommand: cmd is List ? cmd.whereType<String>().toList(growable: false) : null,
    );
  }
}

class InstallerItem {
  const InstallerItem({
    required this.name,
    required this.path,
    required this.size,
    required this.modifiedMs,
    required this.ageDays,
    required this.kind,
  });

  final String name;
  final String path;
  final int size;
  final int modifiedMs;
  final int ageDays;
  final String kind;

  factory InstallerItem.fromJson(Map<String, dynamic> json) => InstallerItem(
        name: json['name'] as String? ?? '',
        path: json['path'] as String? ?? '',
        size: (json['size'] as num?)?.toInt() ?? 0,
        modifiedMs: (json['modified_ms'] as num?)?.toInt() ?? 0,
        ageDays: (json['age_days'] as num?)?.toInt() ?? 0,
        kind: json['kind'] as String? ?? '',
      );
}

class DuplicateFile {
  const DuplicateFile({required this.path, required this.size, required this.modifiedMs});

  final String path;
  final int size;
  final int modifiedMs;

  factory DuplicateFile.fromJson(Map<String, dynamic> json) => DuplicateFile(
        path: json['path'] as String? ?? '',
        size: (json['size'] as num?)?.toInt() ?? 0,
        modifiedMs: (json['modified_ms'] as num?)?.toInt() ?? 0,
      );
}

class DuplicateGroup {
  const DuplicateGroup({
    required this.hash,
    required this.size,
    required this.wastedBytes,
    required this.files,
  });

  final String hash;
  final int size;
  final int wastedBytes;
  final List<DuplicateFile> files;

  factory DuplicateGroup.fromJson(Map<String, dynamic> json) {
    final files = (json['files'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(DuplicateFile.fromJson)
        .toList(growable: false);
    return DuplicateGroup(
      hash: json['hash'] as String? ?? '',
      size: (json['size'] as num?)?.toInt() ?? 0,
      wastedBytes: (json['wasted_bytes'] as num?)?.toInt() ?? 0,
      files: files,
    );
  }
}

class OrphanItem {
  const OrphanItem({
    required this.name,
    required this.path,
    required this.root,
    required this.bytes,
    required this.files,
    required this.lastModifiedMs,
    required this.ageDays,
  });

  final String name;
  final String path;
  final String root;
  final int bytes;
  final int files;
  final int lastModifiedMs;
  final int ageDays;

  factory OrphanItem.fromJson(Map<String, dynamic> json) => OrphanItem(
        name: json['name'] as String? ?? '',
        path: json['path'] as String? ?? '',
        root: json['root'] as String? ?? '',
        bytes: (json['bytes'] as num?)?.toInt() ?? 0,
        files: (json['files'] as num?)?.toInt() ?? 0,
        lastModifiedMs: (json['last_modified_ms'] as num?)?.toInt() ?? 0,
        ageDays: (json['age_days'] as num?)?.toInt() ?? 0,
      );
}

class ToolchainVersion {
  const ToolchainVersion({
    required this.version,
    required this.path,
    required this.bytes,
    required this.latest,
    required this.recommended,
    required this.actionKind,
    required this.command,
    required this.commandText,
    required this.guide,
    required this.detail,
    required this.openPath,
  });

  final String version;
  final String path;
  final int bytes;
  final bool latest;
  final bool recommended;
  final String actionKind;
  final List<String> command;
  final String commandText;
  final String guide;
  final String detail;

  /// Existing local exe / directory reported by the engine; may be opened by
  /// clicking the hyperlink in the UI (empty when nothing exists on disk).
  final String openPath;

  factory ToolchainVersion.fromJson(Map<String, dynamic> json) => ToolchainVersion(
        version: json['version'] as String? ?? '',
        path: json['path'] as String? ?? '',
        bytes: (json['bytes'] as num?)?.toInt() ?? 0,
        latest: json['latest'] as bool? ?? false,
        recommended: json['recommended'] as bool? ?? false,
        actionKind: json['action_kind'] as String? ?? '',
        command: (json['command'] as List<dynamic>? ?? const []).whereType<String>().toList(growable: false),
        commandText: json['command_text'] as String? ?? '',
        guide: json['guide'] as String? ?? '',
        detail: json['detail'] as String? ?? '',
        openPath: json['open_path'] as String? ?? '',
      );
}

class ToolchainGroupModel {
  const ToolchainGroupModel({
    required this.toolchain,
    required this.kind,
    required this.hasMultiple,
    required this.versions,
  });

  final String toolchain;
  final String kind;
  final bool hasMultiple;
  final List<ToolchainVersion> versions;

  factory ToolchainGroupModel.fromJson(Map<String, dynamic> json) => ToolchainGroupModel(
        toolchain: json['toolchain'] as String? ?? '',
        kind: json['kind'] as String? ?? '',
        hasMultiple: json['has_multiple'] as bool? ?? false,
        versions: (json['versions'] as List<dynamic>? ?? const [])
            .whereType<Map<String, dynamic>>()
            .map(ToolchainVersion.fromJson)
            .toList(growable: false),
      );
}

class DriveInfo {
  const DriveInfo({
    required this.path,
    required this.name,
    required this.label,
    required this.fs,
    required this.kind,
    required this.total,
    required this.free,
  });

  final String path;
  final String name;
  final String label;
  final String fs;
  final String kind; // fixed | removable | network | other
  final int total;
  final int free;

  int get used => total > free ? total - free : 0;

  double get usageRatio => total <= 0 ? 0 : (used / total).clamp(0.0, 1.0);

  factory DriveInfo.fromJson(Map<String, dynamic> json) => DriveInfo(
        path: json['path'] as String? ?? '',
        name: json['name'] as String? ?? '',
        label: json['label'] as String? ?? '',
        fs: json['fs'] as String? ?? '',
        kind: json['kind'] as String? ?? 'fixed',
        total: (json['total'] as num?)?.toInt() ?? 0,
        free: (json['free'] as num?)?.toInt() ?? 0,
      );
}

class OperationLogEntry {
  const OperationLogEntry({
    required this.tsMs,
    required this.action,
    required this.target,
    required this.ok,
    required this.bytes,
    required this.message,
  });

  final int tsMs;
  final String action;
  final String target;
  final bool ok;
  final int bytes;
  final String message;

  factory OperationLogEntry.fromJson(Map<String, dynamic> json) => OperationLogEntry(
        tsMs: (json['ts_ms'] as num?)?.toInt() ?? 0,
        action: json['action'] as String? ?? '',
        target: json['target'] as String? ?? '',
        ok: json['ok'] as bool? ?? false,
        bytes: (json['bytes'] as num?)?.toInt() ?? 0,
        message: json['message'] as String? ?? '',
      );
}

String formatTimestamp(int millis) {
  if (millis <= 0) return '-';
  final dt = DateTime.fromMillisecondsSinceEpoch(millis);
  String two(int v) => v.toString().padLeft(2, '0');
  return '${dt.year}-${two(dt.month)}-${two(dt.day)} ${two(dt.hour)}:${two(dt.minute)}';
}
