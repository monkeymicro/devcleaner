import 'package:material_ui/material_ui.dart';

import '../models/scan_models.dart';

/// Standard notice builder for finished destructive task events.
String? describeActionDone(Map<String, dynamic> e) {
  final dryRun = e['dry_run'] == true;
  final failed = (e['failed'] as List<dynamic>?)?.length ?? 0;
  if (dryRun) {
    if (e['would_trash'] != null) {
      return '预演：将移入回收站 ${e['would_trash']} 项，预计释放 ${formatBytes((e['freed_bytes'] as num?)?.toInt() ?? 0)}（Dry-Run 已开启，未实际执行）';
    }
    return '${e['message'] ?? '预演完成'}（Dry-Run 已开启，未实际执行）';
  }
  if (e['trashed'] != null) {
    return '已移入回收站 ${e['trashed']} 项，释放 ${formatBytes((e['freed_bytes'] as num?)?.toInt() ?? 0)}'
        '${failed > 0 ? '，$failed 项失败' : ''}';
  }
  if (e['results'] != null) {
    final results = (e['results'] as List<dynamic>).whereType<Map<String, dynamic>>();
    final okCount = results.where((r) => r['ok'] == true).length;
    final details = results.where((r) => r['ok'] != true).map((r) => r['message'] ?? '').join('；');
    return '${e['message'] ?? '提权操作完成'}（成功 $okCount / ${results.length}）${details.isEmpty ? '' : '：$details'}';
  }
  final message = e['message'] as String? ?? '';
  if (e['success'] == true) return '$message 完成';
  return failed > 0 ? '$message，$failed 项失败' : message;
}

bool isDryRunEvent(Map<String, dynamic> e) => e['dry_run'] == true;

void showSupportDialog(BuildContext context, {String? freedText}) {
  showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('支持 DevCleaner'),
      content: Text(
        '${freedText == null ? '' : '$freedText\n\n'}'
        'DevCleaner 是免费开源项目。如果它帮你省出了不少磁盘空间，'
        '欢迎在 GitHub 上点一个 Star，或通过仓库 Sponsor 入口（GitHub Sponsors / Ko-fi / 爱发电）支持后续开发。\n\n'
        '我们不会弹窗催捐，也不会锁定任何功能。',
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: const Text('好的')),
      ],
    ),
  );
}

/// Info/result banner. When `freedBytes > 0` it becomes the light-weight
/// "本次为您释放了 XX 空间" result card with a subtle support link.
Widget moduleBanner(
  ColorScheme scheme,
  String text, {
  bool isError = false,
  BuildContext? supportContext,
  int freedBytes = 0,
}) {
  final isResult = !isError && freedBytes > 0;
  final bg = isError ? scheme.errorContainer : (isResult ? scheme.primaryContainer.withValues(alpha: 0.45) : scheme.secondaryContainer);
  final fg = isError ? scheme.onErrorContainer : (isResult ? scheme.onPrimaryContainer : scheme.onSecondaryContainer);
  final display = isResult ? '本次为您释放了 ${formatBytes(freedBytes)} 空间 · $text' : text;
  return Container(
    margin: const EdgeInsets.only(bottom: 12),
    padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
    decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(10)),
    child: Row(
      children: [
        Icon(isError ? Icons.error_outline : (isResult ? Icons.check_circle_outline : Icons.info_outline), size: 18, color: fg),
        const SizedBox(width: 8),
        Expanded(child: Text(display, style: TextStyle(color: fg, fontSize: 13))),
        if (isResult && supportContext != null)
          TextButton(
            onPressed: () => showSupportDialog(supportContext, freedText: '本次为您释放了 ${formatBytes(freedBytes)} 空间。'),
            style: TextButton.styleFrom(visualDensity: VisualDensity.compact),
            child: const Text('支持项目', style: TextStyle(fontSize: 12)),
          ),
      ],
    ),
  );
}

Widget moduleStat(String label, String value) {
  return Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      Text('$label ', style: const TextStyle(fontSize: 12.5, color: Colors.black54)),
      Text(value, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600)),
    ],
  );
}

class ModuleToolbar extends StatelessWidget {
  const ModuleToolbar({
    super.key,
    required this.title,
    required this.subtitle,
    required this.actions,
  });

  final String title;
  final String subtitle;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 12, 12),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600)),
                  const SizedBox(height: 3),
                  Text(subtitle, style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant)),
                ],
              ),
            ),
            const SizedBox(width: 12),
            ...actions,
          ],
        ),
      ),
    );
  }
}
