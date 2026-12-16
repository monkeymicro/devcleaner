import 'package:material_ui/material_ui.dart';

/// Global "currently selected disk" shared between the disk-selection home
/// page and the disk-scoped modules (dev cache, installers, duplicates).
class DiskScope {
  DiskScope._();

  static final ValueNotifier<String?> diskRoot = ValueNotifier<String?>(null);

  static String get current => diskRoot.value ?? '';

  static String get label => current.isEmpty ? '默认位置' : current;
}
