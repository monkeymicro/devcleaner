import 'dart:async';
import 'dart:io';

import 'package:devcleaner_ui/core/engine_service.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('rust engine streams progress and returns a tree for directory_scan', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_e2e_');
    try {
      final sub = Directory('${root.path}${Platform.pathSeparator}a${Platform.pathSeparator}b');
      await sub.create(recursive: true);
      await File('${sub.path}${Platform.pathSeparator}deep.bin').writeAsBytes(List.filled(300, 0));
      await File('${root.path}${Platform.pathSeparator}top.txt').writeAsBytes(List.filled(100, 1));

      final service = EngineService();
      final done = Completer<Map<String, dynamic>>();
      var progressEvents = 0;
      final sub2 = service.events.listen((event) {
        if (event['type'] == 'progress') progressEvents++;
        if (event['type'] == 'done' && !done.isCompleted) done.complete(event);
        if (event['type'] == 'error' && !done.isCompleted) done.completeError(StateError('${event['message']}'));
      });

      final code = service.start('directory_scan', {'root': root.path, 'workers': 2});
      expect(code, 0);
      final result = await done.future.timeout(const Duration(seconds: 10));
      await Future<void>.delayed(const Duration(milliseconds: 50));
      await sub2.cancel();

      expect(result['bytes'], 400);
      expect(result['files'], 2);
      expect(result['dirs'], 2);
      final children = result['root']['children'] as List<dynamic>;
      expect((children.first as Map<String, dynamic>)['name'], 'a');
      expect((children.first as Map<String, dynamic>)['size'], 300);
      expect(progressEvents, greaterThan(0));
      service.dispose();
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('protected system path is rejected by the engine', () async {
    final service = EngineService();
    final events = <Map<String, dynamic>>[];
    final sub = service.events.listen(events.add);
    final target = Platform.isWindows ? r'C:\Windows\System32' : '/etc';
    service.start('directory_scan', {'root': target});
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(events.where((e) => e['type'] == 'error'), isNotEmpty);
    await sub.cancel();
    service.dispose();
  });
}
