import 'package:devcleaner_ui/models/scan_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('ScanNode parses nested json and walks pre-order', () {
    final json = {
      'name': 'root',
      'path': r'C:\root',
      'size': 400,
      'files': 2,
      'subdirs': 2,
      'children': [
        {
          'name': 'a',
          'path': r'C:\root\a',
          'size': 300,
          'files': 1,
          'subdirs': 1,
          'children': [
            {
              'name': 'b',
              'path': r'C:\root\a\b',
              'size': 300,
              'files': 1,
              'subdirs': 0,
              'children': <dynamic>[],
            }
          ],
        },
        {
          'name': 'top.txt',
          'path': r'C:\root\top.txt',
          'size': 100,
          'files': 1,
          'subdirs': 0,
          'children': <dynamic>[],
        },
      ],
    };
    final node = ScanNode.fromJson(json);
    expect(node.children.length, 2);
    expect(node.walk().map((n) => n.name).toList(), ['root', 'a', 'b', 'top.txt']);
    expect(node.size, 400);
  });

  test('formatBytes formats human readable sizes', () {
    expect(formatBytes(0), '0 B');
    expect(formatBytes(512), '512 B');
    expect(formatBytes(1024), '1.00 KB');
    expect(formatBytes(1024 * 1024 * 45), '45.0 MB');
    expect(formatBytes(1024 * 1024 * 1024 * 450), '450 GB');
  });
}
