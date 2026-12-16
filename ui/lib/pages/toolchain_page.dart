import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/engine_service.dart';
import '../core/path_opener.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class ToolchainPage extends StatefulWidget {
  const ToolchainPage({super.key});

  @override
  State<ToolchainPage> createState() => _ToolchainPageState();
}

class _ToolchainPageState extends State<ToolchainPage> {
  late final EngineService _service;
  StreamSubscription<Map<String, dynamic>>? _sub;
  bool _scanning = false;
  int _freedBytes = 0;
  bool _acting = false;
  String _current = '';
  int _done = 0;
  int _total = 0;
  String? _error;
  String? _notice;
  List<ToolchainGroupModel> _groups = const [];
  bool _onlyMulti = false;
  int _totalItems = 0;
  int _recommendedCount = 0;
  int _recommendedBytes = 0;

  @override
  void initState() {
    super.initState();
    _service = EngineService();
    _sub = _service.events.listen(_onEvent);
  }

  @override
  void dispose() {
    _sub?.cancel();
    _service.dispose();
    super.dispose();
  }

  void _onEvent(Map<String, dynamic> e) {
    if (!mounted) return;
    switch (e['type']) {
      case 'progress':
        setState(() {
          _current = e['current'] as String? ?? '';
          _done = (e['done'] as num?)?.toInt() ?? 0;
          _total = (e['total'] as num?)?.toInt() ?? 0;
        });
        break;
      case 'done':
        if (_acting) {
          final dryRun = isDryRunEvent(e);
          final success = e['success'] == true;
          setState(() {
            _acting = false;
            _notice = describeActionDone(e);
            _freedBytes = isDryRunEvent(e) ? 0 : (e['freed_bytes'] as num?)?.toInt() ?? 0;
          });
          if (!dryRun && success) _scan();
          break;
        }
        final raw = e['groups'] as List<dynamic>? ?? const [];
        setState(() {
          _scanning = false;
          _groups = raw
              .whereType<Map<String, dynamic>>()
              .map(ToolchainGroupModel.fromJson)
              .toList(growable: false);
          _totalItems = (e['total_items'] as num?)?.toInt() ?? 0;
          _recommendedCount = (e['recommended_count'] as num?)?.toInt() ?? 0;
          _recommendedBytes = (e['recommended_bytes'] as num?)?.toInt() ?? 0;
        });
        break;
      case 'cancelled':
        setState(() => _scanning = false);
        break;
      case 'error':
        setState(() {
          _scanning = false;
          _acting = false;
          _error = e['message'] as String? ?? '未知错误';
        });
        break;
    }
  }

  void _runPrivileged(ToolchainVersion v) {
    final oem = v.command.length >= 3 ? v.command[2] : v.path;
    setState(() {
      _acting = true;
      _notice = null;
      _error = null;
    });
    _service.start('privileged_helper', {
      'actions': [
        {'kind': 'delete_driver', 'target': oem, 'label': v.version}
      ],
    });
  }

  void _scan() {
    setState(() {
      _scanning = true;
      _acting = false;
      _error = null;
      _notice = null;
      _freedBytes = 0;
      _current = '';
      _done = 0;
      _total = 0;
      _groups = const [];
      _totalItems = 0;
      _recommendedCount = 0;
      _recommendedBytes = 0;
    });
    _service.start('toolchains', const {});
  }

  Future<void> _openPath(ToolchainVersion v) async {
    if (v.openPath.isEmpty) return;
    final error = await openLocalPath(v.openPath);
    if (!mounted) return;
    setState(() {
      if (error == null) {
        final isExe = v.openPath.toLowerCase().endsWith('.exe');
        _notice = isExe ? '已启动：${v.openPath}' : '已在文件管理器中打开：${v.openPath}';
        _error = null;
      } else {
        _error = error;
      }
    });
  }

  Future<void> _copyCommand(String text, String label) async {
    await Clipboard.setData(ClipboardData(text: text));
    if (!mounted) return;
    setState(() => _notice = '已复制 $label 的卸载命令到剪贴板（需要管理员权限时请在提权终端中执行）');
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final visibleGroups = _onlyMulti ? _groups.where((g) => g.hasMultiple).toList(growable: false) : _groups;
    final driverCount = _groups.where((g) => g.kind == 'driver').length;
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '多版本编译链与驱动',
            subtitle: '系统级检测（不受首页磁盘选择影响）：按系列聚合版本——Windows 解析 pnputil 驱动、vswhere/MSVC、Windows SDK、CUDA、rustup；'
                'Linux 检查旧内核、/usr/local/cuda-*、gcc/clang 与 rustup。只标记“同系列存在更新版本”的旧版，不做强制静默删除。',
            actions: [
              if (_acting)
                FilledButton.tonalIcon(
                  onPressed: null,
                  icon: const Icon(Icons.admin_panel_settings_outlined, size: 18),
                  label: const Text('等待管理员授权并执行…'),
                )
              else if (_scanning)
                FilledButton.tonalIcon(
                  onPressed: _service.cancel,
                  icon: const Icon(Icons.stop_circle_outlined, size: 18),
                  label: const Text('取消'),
                )
              else
                FilledButton.icon(
                  onPressed: _scan,
                  icon: const Icon(Icons.radar, size: 18),
                  label: const Text('开始检测'),
                ),
            ],
          ),
          const SizedBox(height: 12),
          if (_error != null) moduleBanner(scheme, _error!, isError: true),
          if (_notice != null) moduleBanner(scheme, _notice!, supportContext: context, freedBytes: _freedBytes),
          if (_scanning || _acting)
            Card(
              margin: const EdgeInsets.only(bottom: 12),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(18, 14, 18, 14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        SizedBox(
                          width: 16,
                          height: 16,
                          child: CircularProgressIndicator(strokeWidth: 2, color: scheme.primary),
                        ),
                        const SizedBox(width: 10),
                        Text(_acting ? '正在等待管理员授权并执行清理…' : '正在枚举版本并统计体积…',
                            style: TextStyle(fontWeight: FontWeight.w600, color: scheme.primary)),
                        const Spacer(),
                        if (!_acting && _total > 0) Text('$_done / $_total', style: const TextStyle(fontSize: 12)),
                      ],
                    ),
                    const SizedBox(height: 10),
                    LinearProgressIndicator(
                      value: (!_acting && _total > 0) ? _done / _total : null,
                      borderRadius: BorderRadius.circular(2),
                      minHeight: 4,
                    ),
                    if (_current.isNotEmpty) ...[
                      const SizedBox(height: 10),
                      Text(
                        _current,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          if (!_scanning && _groups.isNotEmpty)
            Card(
              margin: const EdgeInsets.only(bottom: 10),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(18, 12, 12, 12),
                child: Row(
                  children: [
                    Expanded(
                      child: Wrap(
                        spacing: 20,
                        runSpacing: 4,
                        children: [
                          moduleStat('系列', '${_groups.length} 个（驱动包 $driverCount 个）'),
                          moduleStat('版本条目', '$_totalItems 个'),
                          moduleStat('建议清理旧版', '$_recommendedCount 个'),
                          moduleStat('旧版合计', formatBytes(_recommendedBytes)),
                        ],
                      ),
                    ),
                    FilterChip(
                      label: const Text('仅看多版本系列', style: TextStyle(fontSize: 12)),
                      selected: _onlyMulti,
                      onSelected: (v) => setState(() => _onlyMulti = v),
                    ),
                  ],
                ),
              ),
            ),
          Expanded(
            child: _groups.isEmpty
                ? Center(
                    child: Text(
                      _scanning ? '' : '尚未检测。点击「开始检测」查看驱动与多版本编译链。',
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
                  )
                : visibleGroups.isEmpty
                    ? Center(child: Text('没有多版本系列。', style: TextStyle(color: scheme.onSurfaceVariant)))
                    : ListView.separated(
                        itemCount: visibleGroups.length,
                        separatorBuilder: (_, _) => const SizedBox(height: 8),
                        itemBuilder: (context, index) => _buildGroupCard(scheme, visibleGroups[index]),
                      ),
          ),
        ],
      ),
    );
  }

  Widget _buildGroupCard(ColorScheme scheme, ToolchainGroupModel group) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 10, 16, 10),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(group.kind == 'driver' ? Icons.usb_outlined : Icons.memory_outlined,
                    size: 17, color: scheme.onSurfaceVariant),
                const SizedBox(width: 6),
                Expanded(
                  child: Text(group.toolchain,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                ),
                if (group.hasMultiple) _tag('存在多个版本', scheme.primaryContainer, scheme.onPrimaryContainer),
              ],
            ),
            const SizedBox(height: 6),
            for (final v in group.versions) _buildVersionRow(scheme, group, v),
          ],
        ),
      ),
    );
  }

  Widget _tag(String text, Color bg, Color fg) {
    return Container(
      margin: const EdgeInsets.only(left: 6),
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(4)),
      child: Text(text, style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w600, color: fg)),
    );
  }

  Widget _buildVersionRow(ColorScheme scheme, ToolchainGroupModel group, ToolchainVersion v) {
    return Container(
      margin: const EdgeInsets.only(top: 4),
      padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
      decoration: BoxDecoration(
        color: v.recommended ? scheme.tertiaryContainer.withValues(alpha: 0.35) : scheme.surfaceContainerLowest,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: scheme.outlineVariant.withValues(alpha: 0.5)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Text(v.version, style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, fontFamily: 'Consolas')),
              if (v.latest) _tag('最新版', scheme.secondaryContainer, scheme.onSecondaryContainer),
              if (v.recommended) _tag('建议卸载旧版', scheme.tertiaryContainer, scheme.onTertiaryContainer),
              const Spacer(),
              Text(formatBytes(v.bytes), style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600)),
            ],
          ),
          if (v.path.isNotEmpty) ...[
            const SizedBox(height: 2),
            Text(v.path,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant, fontFamily: 'Consolas')),
          ],
          if (v.detail.isNotEmpty) ...[
            const SizedBox(height: 2),
            Text(v.detail, style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant)),
          ],
          if (v.openPath.isNotEmpty) ...[
            const SizedBox(height: 5),
            Tooltip(
              message: v.openPath.toLowerCase().endsWith('.exe') ? '点击运行该卸载程序' : '点击在文件管理器中打开该路径',
              child: InkWell(
                borderRadius: BorderRadius.circular(4),
                onTap: () => _openPath(v),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 2),
                  child: Row(
                    children: [
                      Icon(Icons.open_in_new, size: 14, color: scheme.primary),
                      const SizedBox(width: 4),
                      Expanded(
                        child: Text(
                          v.openPath,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 11.5,
                            fontFamily: 'Consolas',
                            color: scheme.primary,
                            decoration: TextDecoration.underline,
                            decorationColor: scheme.primary,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ],
          if (v.commandText.isNotEmpty) ...[
            const SizedBox(height: 6),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
              decoration: BoxDecoration(
                color: scheme.surfaceContainerHighest.withValues(alpha: 0.6),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                children: [
                  Expanded(
                    child: SelectableText(v.commandText,
                        style: const TextStyle(fontSize: 11.5, fontFamily: 'Consolas')),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    onPressed: () => _copyCommand(v.commandText, '${group.toolchain} ${v.version}'),
                    icon: const Icon(Icons.copy_outlined, size: 15),
                    label: const Text('复制命令', style: TextStyle(fontSize: 12)),
                    style: OutlinedButton.styleFrom(
                      visualDensity: VisualDensity.compact,
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                    ),
                  ),
                  if (v.recommended && v.actionKind == 'driver_delete') ...[
                    const SizedBox(width: 6),
                    FilledButton.tonalIcon(
                      onPressed: _acting ? null : () => _runPrivileged(v),
                      icon: const Icon(Icons.admin_panel_settings_outlined, size: 15),
                      label: const Text('管理员执行清理', style: TextStyle(fontSize: 12)),
                      style: FilledButton.styleFrom(
                        visualDensity: VisualDensity.compact,
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ],
          if (v.guide.isNotEmpty) ...[
            const SizedBox(height: 5),
            Text(v.guide, style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant, height: 1.45)),
          ],
        ],
      ),
    );
  }
}
