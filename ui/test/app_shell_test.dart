import 'package:devcleaner_ui/main.dart';
import 'package:devcleaner_ui/pages/module_common.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('app shell shows disk guide home and module pages', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(const DevCleanerApp());
    await tester.pumpAndSettle();
    expect(find.text('DevCleaner'), findsOneWidget);
    expect(find.text('磁盘选择'), findsWidgets);
    expect(find.text('用户使用指引'), findsOneWidget);
    expect(find.text('刷新磁盘信息'), findsOneWidget);
    expect(find.text('支持项目'), findsOneWidget);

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

    await tester.tap(find.text('操作日志').first);
    await tester.pumpAndSettle();
    expect(find.text('完整操作日志（JSON Lines）'), findsOneWidget);
  });

  testWidgets('support dialog shows clickable GitHub link with icon', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(const DevCleanerApp());
    await tester.pumpAndSettle();
    await tester.tap(find.text('支持项目'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('support-github-link')), findsOneWidget);
    expect(find.text('monkeymicro/devcleaner'), findsOneWidget);
    expect(find.byType(GithubMark), findsWidgets);
    await tester.tap(find.text('好的'));
    await tester.pumpAndSettle();
  });

  testWidgets('pages stay mounted when switching modules', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(const DevCleanerApp());
    await tester.pumpAndSettle();

    await tester.tap(find.text('开发包缓存'));
    await tester.pumpAndSettle();
    expect(find.text('扫描缓存'), findsOneWidget);

    await tester.tap(find.text('历史安装包'));
    await tester.pumpAndSettle();
    expect(find.text('扫描安装包'), findsOneWidget);
    // The dev-cache page is still mounted offstage (state/timers preserved).
    expect(find.text('扫描缓存', skipOffstage: false), findsOneWidget);

    await tester.tap(find.text('磁盘选择').first);
    await tester.pumpAndSettle();
    expect(find.text('用户使用指引', skipOffstage: false), findsOneWidget);
  });
}
