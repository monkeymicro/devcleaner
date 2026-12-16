import 'package:material_ui/material_ui.dart';

import '../core/path_opener.dart';
import '../models/scan_models.dart';

/// Official repository URL (also used by the support dialog).
const String kRepoUrl = 'https://github.com/monkeymicro/devcleaner';

/// GitHub Octocat mark drawn from the official 24x24 simple-icons path so the
/// support dialog can show the recognizable GitHub icon without extra assets.
class GithubMark extends StatelessWidget {
  const GithubMark({super.key, this.size = 18, this.color});

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final paintColor = color ?? IconTheme.of(context).color ?? Theme.of(context).colorScheme.onSurface;
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _GithubPainter(paintColor)),
    );
  }
}

class _GithubPainter extends CustomPainter {
  _GithubPainter(this.color);
  final Color color;

  static const String _path =
      'M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 '
      '0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7'
      'c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 '
      '3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 '
      '1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 '
      '1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 '
      '1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 '
      '2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12';

  static final Path _markPath = _parseSvgPath(_path);

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.width / 24.0;
    canvas.save();
    canvas.scale(scale, scale);
    canvas.drawPath(
      _markPath,
      Paint()
        ..color = color
        ..style = PaintingStyle.fill
        ..isAntiAlias = true,
    );
    canvas.restore();
  }

  /// Minimal SVG path parser supporting the absolute M / C / c commands used
  /// by the GitHub mark (and implicit repeated coordinate groups).
  static Path _parseSvgPath(String d) {
    final tokens = RegExp(r'[MmLlCcZz]|-?\d*\.?\d+(?:e-?\d+)?').allMatches(d).map((m) => m.group(0)!).toList();
    final path = Path();
    var i = 0;
    var cx = 0.0, cy = 0.0;
    var startX = 0.0, startY = 0.0;
    String? cmd;
    double next() => double.parse(tokens[i++]);

    while (i < tokens.length) {
      final token = tokens[i];
      if (RegExp(r'^[A-Za-z]$').hasMatch(token)) {
        cmd = token;
        i++;
        if (cmd == 'Z' || cmd == 'z') {
          path.close();
          cx = startX;
          cy = startY;
          continue;
        }
      }
      switch (cmd) {
        case 'M':
          cx = next();
          cy = next();
          startX = cx;
          startY = cy;
          path.moveTo(cx, cy);
          cmd = 'L';
          break;
        case 'm':
          cx += next();
          cy += next();
          startX = cx;
          startY = cy;
          path.moveTo(cx, cy);
          cmd = 'l';
          break;
        case 'L':
          cx = next();
          cy = next();
          path.lineTo(cx, cy);
          break;
        case 'l':
          cx += next();
          cy += next();
          path.lineTo(cx, cy);
          break;
        case 'C':
          final x1 = next(), y1 = next(), x2 = next(), y2 = next(), x3 = next(), y3 = next();
          path.cubicTo(x1, y1, x2, y2, x3, y3);
          cx = x3;
          cy = y3;
          break;
        case 'c':
          final x1 = cx + next(), y1 = cy + next();
          final x2 = cx + next(), y2 = cy + next();
          final x3 = cx + next(), y3 = cy + next();
          path.cubicTo(x1, y1, x2, y2, x3, y3);
          cx = x3;
          cy = y3;
          break;
        case 'H':
          cx = next();
          path.lineTo(cx, cy);
          break;
        case 'h':
          cx += next();
          path.lineTo(cx, cy);
          break;
        case 'V':
          cy = next();
          path.lineTo(cx, cy);
          break;
        case 'v':
          cy += next();
          path.lineTo(cx, cy);
          break;
        case 'S':
          final x2 = next(), y2 = next(), x3 = next(), y3 = next();
          path.quadraticBezierTo(x2, y2, x3, y3);
          cx = x3;
          cy = y3;
          break;
        case 'A':
          // Not used by the GitHub mark; consume 7 parameters defensively.
          next(); next(); next(); next(); next();
          cx = next();
          cy = next();
          path.lineTo(cx, cy);
          break;
        default:
          // Unknown token: stop to avoid an infinite loop.
          i = tokens.length;
      }
    }
    return path;
  }

  @override
  bool shouldRepaint(covariant _GithubPainter oldDelegate) => oldDelegate.color != color;
}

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
    builder: (dialogContext) {
      String? linkError;
      return StatefulBuilder(
        builder: (dialogContext, setDialogState) => AlertDialog(
          title: const Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              GithubMark(size: 22),
              SizedBox(width: 8),
              Text('支持 DevCleaner'),
            ],
          ),
          content: SizedBox(
            width: 420,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (freedText != null) ...[
                  Text(freedText, style: const TextStyle(fontWeight: FontWeight.w600)),
                  const SizedBox(height: 10),
                ],
                const Text(
                  'DevCleaner 是 Apache-2.0 协议的免费开源项目。如果它帮你省出了不少磁盘空间，'
                  '欢迎在 GitHub 上点一个 Star，或通过仓库 Sponsor 入口（GitHub Sponsors / Ko-fi / 爱发电）支持后续开发。\n\n'
                  '我们不会弹窗催捐，也不会锁定任何功能。',
                ),
                const SizedBox(height: 14),
                Material(
                  color: const Color(0xFF24292F),
                  borderRadius: BorderRadius.circular(8),
                  child: InkWell(
                    key: const Key('support-github-link'),
                    borderRadius: BorderRadius.circular(8),
                    onTap: () async {
                      final error = await openExternalUrl(kRepoUrl);
                      if (!dialogContext.mounted) return;
                      if (error != null) {
                        setDialogState(() => linkError = error);
                      }
                    },
                    child: const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                      child: Row(
                        children: [
                          GithubMark(size: 18, color: Colors.white),
                          SizedBox(width: 10),
                          Expanded(
                            child: Text(
                              'monkeymicro/devcleaner',
                              style: TextStyle(color: Colors.white, fontSize: 13, fontWeight: FontWeight.w600),
                            ),
                          ),
                          Icon(Icons.open_in_new, size: 15, color: Colors.white70),
                        ],
                      ),
                    ),
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  '点击上面的 GitHub 图标按钮将在浏览器中打开仓库页面',
                  style: TextStyle(fontSize: 11, color: Theme.of(dialogContext).colorScheme.onSurfaceVariant),
                ),
                if (linkError != null) ...[
                  const SizedBox(height: 8),
                  Text(linkError!, style: TextStyle(fontSize: 11.5, color: Theme.of(dialogContext).colorScheme.error)),
                ],
              ],
            ),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(dialogContext), child: const Text('好的')),
          ],
        ),
      );
    },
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
