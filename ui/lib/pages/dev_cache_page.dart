import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/disk_scope.dart';
import '../core/engine_service.dart';
import '../core/native_engine.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class DevCachePage extends StatefulWidget {
  const DevCachePage({super.key});

  @override
  State<DevCachePage> createState() => _DevCachePageState();
}

class _DevCachePageState extends State<DevCachePage> {
  late EngineService _service;
  StreamSubscription<Map<String, dynamic>>? _sub;
  String? _scanRoot;
  bool _scanning = false;
  int _freedBytes = 0;
  bool _acting = false;
  int _done = 0;
  int _total = 0;
  int _bytes = 0;
  String _current = '';
  String? _error;
  String? _notice;
  List<DevCacheItem> _items = const [];
  final Set<String> _selected = <String>{};

  @override
  void initState() {
    super.initState();
    _attachService();
    DiskScope.diskRoot.addListener(_onDiskChanged);
  }

  void _attachService() {
    _service = EngineService();
    _sub = _service.events.listen(_onEvent);
  }

  void _onDiskChanged() {
    if (!mounted) return;
    final newRoot = DiskScope.diskRoot.value;
    final stale = _scanRoot != null && _scanRoot != newRoot;
    if (stale) {
      _sub?.cancel();
      _service.dispose();
      _attachService();
      setState(() {
        _scanning = false;
        _acting = false;
        _items = const [];
        _selected.clear();
        _freedBytes = 0;
        _error = null;
        _scanRoot = newRoot;
        _notice = '已切换磁盘到 ${newRoot ?? '默认位置'}，请重新扫描。';
      });
    } else {
      setState(() {});
    }
  }

  @override
  void dispose() {
    DiskScope.diskRoot.removeListener(_onDiskChanged);
    _sub?.cancel();
    _service.dispose();
    super.dispose();
  }

  void _onEvent(Map<String, dynamic> e) {
    if (!mounted) return;
    switch (e['type']) {
      case 'progress':
        if (_acting) {
          setState(() => _current = e['current'] as String? ?? '');
        } else {
          setState(() {
            _done = (e['done'] as num?)?.toInt() ?? 0;
            _total = (e['total'] as num?)?.toInt() ?? 0;
            _bytes = (e['bytes'] as num?)?.toInt() ?? 0;
            _current = e['current'] as String? ?? '';
          });
        }
        break;
      case 'done':
        if (_acting) {
          final dryRun = isDryRunEvent(e);
          setState(() {
            _acting = false;
            _notice = describeActionDone(e);
            _freedBytes = isDryRunEvent(e) ? 0 : (e['freed_bytes'] as num?)?.toInt() ?? 0;
          });
          if (!dryRun) _scan();
        } else {
          final raw = e['items'] as List<dynamic>? ?? const [];
          setState(() {
            _scanning = false;
            _items = raw.whereType<Map<String, dynamic>>().map(DevCacheItem.fromJson).toList(growable: false);
            _selected
              ..clear()
              ..addAll(_items.where((i) => i.exists && i.bytes > 0).map((i) => i.id));
          });
        }
        break;
      case 'cancelled':
        setState(() {
          _scanning = false;
          _acting = false;
          _notice = '操作已取消';
        });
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

  void _scan() {
    final rulesDir = NativeEngine.findRulesDir();
    if (rulesDir == null) {
      setState(() => _error = '未找到 rules/ 规则目录，可通过环境变量 DEVCLEANER_RULES_DIR 指定');
      return;
    }
    final diskRoot = DiskScope.diskRoot.value;
    setState(() {
      _scanning = true;
      _acting = false;
      _error = null;
      _notice = null;
      _freedBytes = 0;
      _scanRoot = diskRoot;
      _done = 0;
      _total = 0;
      _bytes = 0;
      _current = '';
      _items = const [];
      _selected.clear();
    });
    _service.start('dev_cache', {
      'rules_dir': rulesDir,
      if (diskRoot != null && diskRoot.isNotEmpty) 'disk_root': diskRoot,
    });
  }

  void _trashSelected() {
    final paths = _items
        .where((i) => _selected.contains(i.id) && i.exists && i.path != null && i.path!.isNotEmpty)
        .map((i) => i.path!)
        .toList();
    if (paths.isEmpty) return;
    setState(() {
      _acting = true;
      _notice = null;
      _error = null;
    });
    _service.start('trash', {'paths': paths});
  }

  void _runCommand(DevCacheItem item) {
    final command = item.cleanCommand;
    if (command == null || command.isEmpty) return;
    setState(() {
      _acting = true;
      _notice = null;
      _error = null;
    });
    _service.start('run_command', {'args': command, 'label': item.name});
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final selectedItems = _items.where((i) => _selected.contains(i.id)).toList();
    final selectedBytes = selectedItems.fold<int>(0, (sum, i) => sum + i.bytes);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '外部 JSON 规则驱动（rules/*.json）',
            subtitle: '扫描范围：${DiskScope.label}（在首页「磁盘选择」切换）。优先执行工具原生命令定位与清理；'
                '缓存位于其他磁盘时不会计入当前结果。',
            actions: [
              if (_scanning)
                FilledButton.tonalIcon(
                  onPressed: _service.cancel,
                  icon: const Icon(Icons.stop_circle_outlined, size: 18),
                  label: const Text('取消'),
                )
              else
                FilledButton.icon(
                  onPressed: _acting ? null : _scan,
                  icon: const Icon(Icons.radar, size: 18),
                  label: const Text('扫描缓存'),
                ),
            ],
          ),
          const SizedBox(height: 12),
          if (_error != null) moduleBanner(scheme, _error!, isError: true),
          if (_notice != null) moduleBanner(scheme, _notice!, supportContext: context, freedBytes: _freedBytes),
          if (_scanning || (_acting && _current.isNotEmpty))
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
                        Text(_acting ? '正在执行清理…' : '正在解析规则与统计缓存体积…',
                            style: TextStyle(fontWeight: FontWeight.w600, color: scheme.primary)),
                        const Spacer(),
                        if (!_acting && _total > 0) Text('规则 $_done / $_total', style: const TextStyle(fontSize: 12)),
                      ],
                    ),
                    const SizedBox(height: 10),
                    LinearProgressIndicator(
                      value: (!_acting && _total > 0) ? _done / _total : null,
                      borderRadius: BorderRadius.circular(2),
                      minHeight: 4,
                    ),
                    const SizedBox(height: 10),
                    Text(
                      _current.isEmpty ? '准备中…' : '$_current   ·   已发现 ${formatBytes(_bytes)}',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant),
                    ),
                  ],
                ),
              ),
            ),
          Expanded(
            child: _items.isEmpty
                ? Center(
                    child: Text(
                      _scanning ? '' : '点击「扫描缓存」开始检测开发包缓存。',
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
                  )
                : ListView.separated(
                    itemCount: _items.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 8),
                    itemBuilder: (context, index) => _buildItemCard(scheme, _items[index]),
                  ),
          ),
          if (_items.isNotEmpty) ...[
            const SizedBox(height: 12),
            Card(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(18, 10, 14, 10),
                child: Row(
                  children: [
                    Icon(Icons.info_outline, size: 17, color: scheme.onSurfaceVariant),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        '已选择 ${selectedItems.length} 项，预计可释放 ${formatBytes(selectedBytes)}。默认移入系统回收站，可随时还原。',
                        style: const TextStyle(fontSize: 12.5),
                      ),
                    ),
                    const SizedBox(width: 12),
                    OutlinedButton.icon(
                      onPressed: _acting || selectedItems.isEmpty ? null : _trashSelected,
                      icon: const Icon(Icons.delete_outline, size: 18),
                      label: Text('移入回收站'),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildItemCard(ColorScheme scheme, DevCacheItem item) {
    final selectable = item.exists && item.bytes > 0;
    final selected = _selected.contains(item.id);
    final sourceLabel = switch (item.source) {
      'command' => '原生命令查询',
      'fallback' => '默认路径',
      'other_disk' => '在其他磁盘',
      _ => '未找到',
    };
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(10, 10, 14, 10),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Checkbox(
              value: selectable && selected,
              onChanged: _acting || !selectable
                  ? null
                  : (v) => setState(() {
                        if (v == true) {
                          _selected.add(item.id);
                        } else {
                          _selected.remove(item.id);
                        }
                      }),
            ),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text(item.name, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600)),
                      const SizedBox(width: 8),
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                        decoration: BoxDecoration(
                          color: item.source == 'command'
                              ? scheme.primaryContainer
                              : scheme.surfaceContainerHighest,
                          borderRadius: BorderRadius.circular(4),
                        ),
                        child: Text(sourceLabel, style: TextStyle(fontSize: 10.5, color: scheme.onSurfaceVariant)),
                      ),
                      const Spacer(),
                      Text(formatBytes(item.bytes),
                          style: TextStyle(
                              fontSize: 13, fontWeight: FontWeight.w700, color: item.exists ? scheme.onSurface : scheme.onSurfaceVariant)),
                    ],
                  ),
                  if (item.description.isNotEmpty) ...[
                    const SizedBox(height: 3),
                    Text(item.description, style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant)),
                  ],
                  const SizedBox(height: 4),
                  Text(
                    item.source == 'other_disk' && item.path != null
                        ? '位于其他磁盘（不计入当前扫描）：${item.path}'
                        : (item.path ?? '未在默认路径或原生命令输出中找到该缓存'),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant, fontFamily: 'Consolas'),
                  ),
                  if (item.exists) ...[
                    const SizedBox(height: 2),
                    Text('${item.files} 个文件${item.note.isEmpty ? '' : ' · ${item.note}'}',
                        style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant)),
                  ],
                ],
              ),
            ),
            if (item.exists) ...[
              const SizedBox(width: 8),
              if (item.cleanCommand != null && item.cleanCommand!.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Tooltip(
                    message: '执行：${item.cleanCommand!.join(' ')}',
                    child: OutlinedButton(
                      onPressed: _acting ? null : () => _runCommand(item),
                      child: const Text('原生清理'),
                    ),
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }
}
