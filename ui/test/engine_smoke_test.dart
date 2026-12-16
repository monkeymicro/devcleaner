import 'dart:async';
import 'dart:io';

import 'package:devcleaner_ui/core/scanner_service.dart';
import 'package:devcleaner_ui/models/scan_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('rust engine streams progress and returns a tree', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_e2e_');
    try {
      final sub = Directory('${root.path}${Platform.pathSeparator}a${Platform.pathSeparator}b');
      await sub.create(recursive: true);
      await File('${sub.path}${Platform.pathSeparator}deep.bin').writeAsBytes(List.filled(300, 0));
      await File('${root.path}${Platform.pathSeparator}top.txt').writeAsBytes(List.filled(100, 1));

      final service = ScannerService();
      final done = Completer<ScanDoneEvent>();
      var progressEvents = 0;
      final sub2 = service.events.listen((event) {
        if (event is ScanProgressEvent) progressEvents++;
        if (event is ScanDoneEvent && !done.isCompleted) done.complete(event);
        if (event is ScanErrorEvent && !done.isCompleted) done.completeError(StateError(event.message));
      });

      final code = service.start(root.path, workers: 2);
      expect(code, 0);
      final result = await done.future.timeout(const Duration(seconds: 10));
      await Future<void>.delayed(const Duration(milliseconds: 50));
      await sub2.cancel();

      expect(result.root.size, 400);
      expect(result.root.files, 2);
      expect(result.root.subdirs, 2);
      expect(result.summary.bytes, 400);
      expect(result.root.children.first.name, 'a');
      expect(result.root.children.first.size, 300);
      expect(progressEvents, greaterThan(0));
      service.dispose();
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('protected system path is rejected by the engine', () async {
    final service = ScannerService();
    final events = <ScanEvent>[];
    final sub = service.events.listen(events.add);
    final target = Platform.isWindows ? r'C:\Windows\System32' : '/etc';
    service.start(target);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(events.whereType<ScanErrorEvent>(), isNotEmpty);
    await sub.cancel();
    service.dispose();
  });
}
