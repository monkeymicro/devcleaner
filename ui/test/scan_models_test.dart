import 'package:devcleaner_ui/models/scan_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('formatBytes formats human readable sizes', () {
    expect(formatBytes(0), '0 B');
    expect(formatBytes(512), '512 B');
    expect(formatBytes(1024), '1.00 KB');
    expect(formatBytes(1024 * 1024 * 45), '45.0 MB');
    expect(formatBytes(1024 * 1024 * 1024 * 450), '450 GB');
  });
}
