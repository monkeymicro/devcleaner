import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:devcleaner_ui/core/engine_service.dart';
import 'package:flutter_test/flutter_test.dart';

Future<Map<String, dynamic>> runTask(String taskId, Map<String, dynamic> request) async {
  final service = EngineService();
  final done = Completer<Map<String, dynamic>>();
  final sub = service.events.listen((e) {
    if (e['type'] == 'done' && !done.isCompleted) done.complete(e);
    if (e['type'] == 'error' && !done.isCompleted) done.completeError(StateError('${e['message']}'));
  });
  final code = service.start(taskId, request);
  expect(code, 0, reason: 'start $taskId');
  final result = await done.future.timeout(const Duration(seconds: 20));
  await Future<void>.delayed(const Duration(milliseconds: 30));
  await sub.cancel();
  service.dispose();
  return result;
}

void main() {
  test('dev_cache task loads external json rules end to end', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_dc_rules_');
    try {
      final rulesDir = Directory('${root.path}/rules')..createSync();
      final cacheDir = Directory('${root.path}/cache_a/sub')..createSync(recursive: true);
      File('${cacheDir.path}/blob.bin').writeAsBytesSync(List.filled(256, 7));
      final rule = {
        'id': 'demo',
        'name': '演示缓存',
        'description': '测试规则',
        'paths': ['${root.path}/cache_a'],
        'note': 'trash',
      };
      File('${rulesDir.path}/demo.json').writeAsStringSync(jsonEncode(rule));
      final result = await runTask('dev_cache', {'rules_dir': rulesDir.path});
      final items = result['items'] as List<dynamic>;
      expect(items.length, 1);
      expect(items.first['id'], 'demo');
      expect(items.first['exists'], true);
      expect(items.first['bytes'], 256);
      expect(items.first['source'], 'fallback');
      expect(result['total_bytes'], 256);
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('dev_cache disk_root restricts results to the selected disk', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_dc_scope_');
    try {
      final disk = Directory('${root.path}/disk_d')..createSync();
      final other = Directory('${root.path}/disk_c')..createSync();
      final onD = Directory('${disk.path}/cache_on_d')..createSync();
      final onC = Directory('${other.path}/cache_on_c')..createSync();
      File('${onD.path}/a.bin').writeAsBytesSync(List.filled(64, 1));
      File('${onC.path}/b.bin').writeAsBytesSync(List.filled(128, 2));
      final rulesDir = Directory('${root.path}/rules')..createSync();
      File('${rulesDir.path}/on_d.json').writeAsStringSync(jsonEncode({
        'id': 'on_d',
        'name': 'D cache',
        'paths': [onD.path],
      }));
      File('${rulesDir.path}/on_c.json').writeAsStringSync(jsonEncode({
        'id': 'on_c',
        'name': 'C cache',
        'paths': [onC.path],
      }));

      final result = await runTask('dev_cache', {
        'rules_dir': rulesDir.path,
        'disk_root': disk.path,
      });
      final items = (result['items'] as List<dynamic>).whereType<Map<String, dynamic>>().toList();
      final itemD = items.firstWhere((i) => i['id'] == 'on_d');
      final itemC = items.firstWhere((i) => i['id'] == 'on_c');
      expect(itemD['exists'], true);
      expect(itemD['bytes'], 64);
      expect(itemC['exists'], false);
      expect(itemC['source'], 'other_disk');
      expect(itemC['bytes'], 0);
      expect(result['total_bytes'], 64);
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('installers task filters by magic and age', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_inst_e2e_');
    try {
      final oldExe = File('${root.path}/old-setup.exe')..writeAsBytesSync([0x4D, 0x5A, 1, 2, 3]);
      final oldTime = DateTime.now().subtract(const Duration(days: 45));
      await oldExe.setLastModified(oldTime);
      final fresh = File('${root.path}/new.exe')..writeAsBytesSync([0x4D, 0x5A, 1]);
      final fake = File('${root.path}/fake.msi')..writeAsBytesSync([1, 2, 3, 4]);
      await fake.setLastModified(oldTime);
      final result = await runTask('installers', {
        'dirs': [root.path],
        'min_age_days': 30,
      });
      final items = result['items'] as List<dynamic>;
      expect(items.length, 1);
      expect(items.first['name'], 'old-setup.exe');
      expect(items.first['kind'], 'exe');
      expect(fresh.existsSync(), true);
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('orphans task flags old unmatched folders and skips recent ones', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_orphan_e2e_');
    try {
      final oldDir = Directory('${root.path}/LegacyToolXYZ')..createSync();
      final oldFile = File('${oldDir.path}/config.bin')..writeAsBytesSync(List.filled(128, 3));
      final oldTime = DateTime.now().subtract(const Duration(days: 200));
      await oldFile.setLastModified(oldTime);
      final recentDir = Directory('${root.path}/FreshToolABC')..createSync();
      File('${recentDir.path}/config.bin').writeAsBytesSync([1, 2, 3]);

      final result = await runTask('orphans', {
        'roots': [root.path],
        'min_age_days': 30,
      });
      final items = result['items'] as List<dynamic>;
      final names = items.map((e) => e['name']).toList();
      expect(names, contains('LegacyToolXYZ'));
      expect(names, isNot(contains('FreshToolABC')));
      final legacy = items.firstWhere((e) => e['name'] == 'LegacyToolXYZ');
      expect(legacy['bytes'], 128);
      expect((legacy['age_days'] as num).toInt(), greaterThan(150));
      expect(result['installed_count'], greaterThan(0));
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('toolchains task returns grouped versions with latest/recommended flags', () async {
    final result = await runTask('toolchains', const {});
    final groups = result['groups'] as List<dynamic>;
    expect(groups, isNotNull);
    if (groups.isNotEmpty) {
      final first = groups.first as Map<String, dynamic>;
      final versions = first['versions'] as List<dynamic>;
      expect(versions, isNotEmpty);
      expect(versions.first['latest'], true);
      expect(first.containsKey('kind'), true);
    }
    expect(result.containsKey('recommended_count'), true);
  });

  test('trash dry-run does not delete and reports potential bytes', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_dryrun_e2e_');
    try {
      final file = File('${root.path}/sample.bin')..writeAsBytesSync(List.filled(300, 1));
      final result = await runTask('trash', {
        'paths': [file.path],
        'dry_run': true,
      });
      expect(result['dry_run'], true);
      expect(result['would_trash'], 1);
      expect(result['trashed'], 0);
      expect(result['freed_bytes'], 300);
      expect(file.existsSync(), true);
    } finally {
      await root.delete(recursive: true);
    }
  });

  test('duplicates task uses three-level funnel and sqlite cache', () async {
    final root = await Directory.systemTemp.createTemp('devcleaner_dup_e2e_');
    try {
      final content = List<int>.generate(5000, (i) => i % 251);
      File('${root.path}/a.pdf').writeAsBytesSync(content);
      Directory('${root.path}/nested').createSync();
      File('${root.path}/nested/b.pdf').writeAsBytesSync(content);
      final other = List<int>.from(content)..[2500] ^= 0xFF;
      File('${root.path}/c.pdf').writeAsBytesSync(other);
      final db = '${root.path}/cache/hash.db';
      final request = {
        'dirs': [root.path],
        'cache_db': db,
        'extensions': ['pdf'],
      };
      final first = await runTask('duplicates', request);
      final groups = first['groups'] as List<dynamic>;
      expect(groups.length, 1);
      expect((groups.first['files'] as List<dynamic>).length, 2);
      expect(first['total_wasted_bytes'], 5000);
      expect(first['level1_candidates'], 3);
      expect(first['level2_candidates'], 2);
      expect(File(db).existsSync(), true);

      final second = await runTask('duplicates', request);
      expect((second['groups'] as List<dynamic>).length, 1);
      expect(second['hash_cache_hits'] as int, greaterThanOrEqualTo(2));
    } finally {
      await root.delete(recursive: true);
    }
  });
}
