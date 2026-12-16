import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../core/native_engine.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class OperationLogPage extends StatefulWidget {
  const OperationLogPage({super.key});

  @override
  State<OperationLogPage> createState() => _OperationLogPageState();
}

class _OperationLogPageState extends State<OperationLogPage> {
  String _logPath = '';
  List<OperationLogEntry> _entries = const [];
  String? _error;
  bool _showDryRun = true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  void _load() {
    try {
      final path = NativeEngine.instance.operationLogPath;
      final file = File(path);
      final entries = <OperationLogEntry>[];
      if (file.existsSync()) {
        final lines = file.readAsLinesSync();
        for (final line in lines.reversed) {
          if (line.trim().isEmpty) continue;
          try {
            final decoded = jsonDecode(line);
            if (decoded is Map<String, dynamic>) {
              entries.add(OperationLogEntry.fromJson(decoded));
            }
          } catch (_) {}
          if (entries.length >= 500) break;
        }
      }
      setState(() {
        _logPath = path;
        _entries = entries;
        _error = null;
      });
    } catch (e) {
      setState(() => _error = '读取操作日志失败：$e');
    }
  }

  String _actionLabel(String action) => switch (action) {
        'trash' => '移入回收站',
        'dry_run_trash' => '预演 · 回收站',
        'run_command' => '原生命令',
        'dry_run_command' => '预演 · 命令',
        'helper' => '提权执行',
        'dry_run_helper' => '预演 · 提权',
        _ => action,
      };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final visible = _showDryRun ? _entries : _entries.where((e) => !e.action.startsWith('dry_run')).toList(growable: false);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '完整操作日志（JSON Lines）',
            subtitle: _logPath.isEmpty ? '日志文件位置由引擎提供' : _logPath,
            actions: [
              FilterChip(
                label: const Text('显示 Dry-Run 预演记录', style: TextStyle(fontSize: 12)),
                selected: _showDryRun,
                onSelected: (v) => setState(() => _showDryRun = v),
              ),
              const SizedBox(width: 10),
              OutlinedButton.icon(
                onPressed: _load,
                icon: const Icon(Icons.refresh, size: 18),
                label: const Text('刷新'),
              ),
            ],
          ),
          const SizedBox(height: 12),
          if (_error != null) moduleBanner(scheme, _error!, isError: true),
          Expanded(
            child: visible.isEmpty
                ? Center(
                    child: Text('暂无操作记录。执行清理或 Dry-Run 预演后，这里会出现逐条记录。',
                        style: TextStyle(color: scheme.onSurfaceVariant)),
                  )
                : ListView.separated(
                    itemCount: visible.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 6),
                    itemBuilder: (context, index) => _buildEntryCard(scheme, visible[index]),
                  ),
          ),
        ],
      ),
    );
  }

  Widget _buildEntryCard(ColorScheme scheme, OperationLogEntry entry) {
    final isDry = entry.action.startsWith('dry_run');
    final badgeBg = entry.ok ? (isDry ? scheme.secondaryContainer : scheme.primaryContainer) : scheme.errorContainer;
    final badgeFg = entry.ok ? (isDry ? scheme.onSecondaryContainer : scheme.onPrimaryContainer) : scheme.onErrorContainer;
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(14, 10, 14, 10),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
              decoration: BoxDecoration(color: badgeBg, borderRadius: BorderRadius.circular(4)),
              child: Text(_actionLabel(entry.action),
                  style: TextStyle(fontSize: 11, fontWeight: FontWeight.w600, color: badgeFg)),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    entry.target,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 12.5, fontFamily: 'Consolas'),
                  ),
                  const SizedBox(height: 2),
                  Text(entry.message, style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant)),
                ],
              ),
            ),
            const SizedBox(width: 12),
            Column(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                Text(formatTimestamp(entry.tsMs), style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant)),
                if (entry.bytes > 0)
                  Text(formatBytes(entry.bytes), style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
