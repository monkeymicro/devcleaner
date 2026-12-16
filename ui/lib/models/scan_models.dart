/// Immutable tree node returned by the Rust scanner.
class ScanNode {
  const ScanNode({
    required this.name,
    required this.path,
    required this.size,
    required this.files,
    required this.subdirs,
    required this.children,
  });

  final String name;
  final String path;
  final int size;
  final int files;
  final int subdirs;
  final List<ScanNode> children;

  factory ScanNode.fromJson(Map<String, dynamic> json) {
    final rawChildren = (json['children'] as List<dynamic>? ?? const []);
    return ScanNode(
      name: json['name'] as String? ?? '',
      path: json['path'] as String? ?? '',
      size: (json['size'] as num?)?.toInt() ?? 0,
      files: (json['files'] as num?)?.toInt() ?? 0,
      subdirs: (json['subdirs'] as num?)?.toInt() ?? 0,
      children: rawChildren
          .whereType<Map<String, dynamic>>()
          .map(ScanNode.fromJson)
          .toList(growable: false),
    );
  }

  /// Pre-order traversal of this subtree (including itself).
  Iterable<ScanNode> walk() sync* {
    yield this;
    for (final child in children) {
      yield* child.walk();
    }
  }
}

class ScanProgress {
  const ScanProgress({required this.files, required this.dirs, required this.bytes, required this.current});

  final int files;
  final int dirs;
  final int bytes;
  final String current;
}

class ScanSummary {
  const ScanSummary({
    required this.elapsedMs,
    required this.files,
    required this.dirs,
    required this.bytes,
    required this.errors,
    this.truncated = false,
  });

  final int elapsedMs;
  final int files;
  final int dirs;
  final int bytes;
  final int errors;

  /// True when the directory tree exceeded the serialization budget and only
  /// the largest folders are included in the returned tree.
  final bool truncated;
}

sealed class ScanEvent {
  const ScanEvent();
}

class ScanProgressEvent extends ScanEvent {
  const ScanProgressEvent(this.progress);
  final ScanProgress progress;
}

class ScanDoneEvent extends ScanEvent {
  const ScanDoneEvent({required this.root, required this.summary});
  final ScanNode root;
  final ScanSummary summary;
}

class ScanCancelledEvent extends ScanEvent {
  const ScanCancelledEvent({required this.elapsedMs, required this.files, required this.dirs, required this.bytes});
  final int elapsedMs;
  final int files;
  final int dirs;
  final int bytes;
}

class ScanErrorEvent extends ScanEvent {
  const ScanErrorEvent(this.message);
  final String message;
}

String formatBytes(int bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  var value = bytes.toDouble();
  var unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  if (unit == 0) return '$bytes B';
  return '${value.toStringAsFixed(value >= 100 ? 0 : value >= 10 ? 1 : 2)} ${units[unit]}';
}
