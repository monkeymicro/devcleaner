import 'package:devcleaner_ui/main.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('app shell shows sidebar modules and scan page', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(const DevCleanerApp());
    await tester.pumpAndSettle();
    expect(find.text('DevCleaner'), findsOneWidget);
    expect(find.text('空间扫描'), findsWidgets);
    expect(find.text('开发包缓存'), findsOneWidget);
    expect(find.text('开始扫描'), findsOneWidget);
    expect(find.text('安全扫描说明'), findsOneWidget);

    await tester.tap(find.text('开发包缓存'));
    await tester.pumpAndSettle();
    expect(find.text('扫描缓存'), findsOneWidget);

    await tester.tap(find.text('重复文件'));
    await tester.pumpAndSettle();
    expect(find.text('开始查重'), findsOneWidget);

    await tester.tap(find.text('卸载残留'));
    await tester.pumpAndSettle();
    expect(find.text('扫描残留'), findsOneWidget);

    await tester.tap(find.text('编译链与驱动'));
    await tester.pumpAndSettle();
    expect(find.text('开始检测'), findsOneWidget);

    await tester.tap(find.text('系统缓存'));
    await tester.pumpAndSettle();
    expect(find.text('规划中 · 后续阶段交付'), findsOneWidget);

    expect(find.text('支持项目'), findsOneWidget);
    await tester.tap(find.text('操作日志').first);
    await tester.pumpAndSettle();
    expect(find.text('完整操作日志（JSON Lines）'), findsOneWidget);
  });

  testWidgets('pages keep their state when switching modules', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(const DevCleanerApp());
    await tester.pumpAndSettle();

    // Edit the scan path, switch away, switch back: the input must persist.
    await tester.enterText(find.byType(TextField).first, r'C:\demo\keep-me');
    await tester.pump();
    await tester.tap(find.text('开发包缓存'));
    await tester.pumpAndSettle();
    expect(find.text('扫描缓存'), findsOneWidget);
    await tester.tap(find.text('历史安装包'));
    await tester.pumpAndSettle();
    expect(find.text('扫描安装包'), findsOneWidget);
    await tester.tap(find.text('空间扫描').first);
    await tester.pumpAndSettle();
    expect(find.text(r'C:\demo\keep-me'), findsOneWidget);
  });
}
