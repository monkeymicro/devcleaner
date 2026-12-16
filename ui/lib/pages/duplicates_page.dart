import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/disk_scope.dart';
import '../core/engine_service.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class DuplicatesPage extends StatefulWidget {
  const DuplicatesPage({super.key});

  @override
  State<DuplicatesPage> createState() => _DuplicatesPageState();
}

class _DuplicatesPageState extends State<DuplicatesPage> {
  late EngineService _service;
  StreamSubscription<Map<String, dynamic>>? _sub;
  String? _scanRoot;
  bool _scanning = false;
  int _freedBytes = 0;
  bool _acting = false;
  String _phase = '';
  int _done = 0;
  int _total = 0;
  String _current = '';
  String? _error;
  String? _notice;
  List<DuplicateGroup> _groups = const [];
  Map<String, dynamic> _summary = const {};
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
        _groups = const [];
        _summary = const {};
        _selected.clear();
        _freedBytes = 0;
        _error = null;
        _scanRoot = newRoot;
        _notice = '已切换磁盘到 ${newRoot ?? '默认位置'}，请重新查重。';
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
            _phase = e['phase'] as String? ?? '';
            _done = (e['done'] as num?)?.toInt() ?? 0;
            _total = (e['total'] as num?)?.toInt() ?? 0;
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
          final raw = e['groups'] as List<dynamic>? ?? const [];
          final groups = raw.whereType<Map<String, dynamic>>().map(DuplicateGroup.fromJson).toList(growable: false);
          setState(() {
            _scanning = false;
            _groups = groups;
            _summary = e;
            _selected
              ..clear()
              ..addAll(groups.expand((g) => g.files.skip(1).map((f) => f.path)));
          });
        }
        break;
      case 'cancelled':
        setState(() {
          _scanning = false;
          _acting = false;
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
    final diskRoot = DiskScope.diskRoot.value;
    setState(() {
      _scanning = true;
      _acting = false;
      _error = null;
      _notice = null;
      _freedBytes = 0;
      _scanRoot = diskRoot;
      _phase = '';
      _done = 0;
      _total = 0;
      _current = '';
      _groups = const [];
      _summary = const {};
      _selected.clear();
    });
    _service.start('duplicates', {
      if (diskRoot != null && diskRoot.isNotEmpty) 'dirs': [diskRoot],
    });
  }

  void _trashSelected() {
    final paths = _selected.toList();
    if (paths.isEmpty) return;
    setState(() {
      _acting = true;
      _notice = null;
      _error = null;
    });
    _service.start('trash', {'paths': paths});
  }

  String get _phaseLabel => switch (_phase) {
        'walk' => '遍历文件并按大小分组',
        'partial' => '第二级：头尾 4KB 部分 BLAKE3',
        'full' => '第三级：全量 BLAKE3 校验',
        _ => '扫描中',
      };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final selectedBytes = _groups
        .expand((g) => g.files)
        .where((f) => _selected.contains(f.path))
        .fold<int>(0, (sum, f) => sum + f.size);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '三级漏斗 BLAKE3 跨目录查重',
            subtitle: '扫描范围：${DiskScope.label}（在首页「磁盘选择」切换，递归扫描整块磁盘，跳过 Windows / Program Files 等系统目录）。'
                '查 doc(x) / xls(x) / ppt(x) / pdf / 常见图片；结果写入本地 SQLite 缓存，二次扫描直接命中。',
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
                  label: const Text('开始查重'),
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
                        Text(_acting ? '正在移入回收站…' : _phaseLabel,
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
                    const SizedBox(height: 10),
                    Text(
                      _current.isEmpty ? '准备中…' : _current,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant),
                    ),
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
                          moduleStat('重复组', '${_groups.length}'),
                          moduleStat('可释放', formatBytes((_summary['total_wasted_bytes'] as num?)?.toInt() ?? 0)),
                          moduleStat('重复副本', '${_summary['duplicate_files'] ?? 0} 个'),
                          moduleStat('缓存命中', '${_summary['hash_cache_hits'] ?? 0} 次'),
                          moduleStat(
                              '耗时',
                              '${((( _summary['elapsed_ms'] as num?)?.toInt() ?? 0) / 1000).toStringAsFixed(2)} s'),
                        ],
                      ),
                    ),
                    TextButton(
                      onPressed: () => setState(() {
                        _selected.clear();
                        for (final g in _groups) {
                          _selected.addAll(g.files.skip(1).map((f) => f.path));
                        }
                      }),
                      child: const Text('每组保留第一个'),
                    ),
                    TextButton(onPressed: () => setState(_selected.clear), child: const Text('清空选择')),
                  ],
                ),
              ),
            ),
          Expanded(
            child: _groups.isEmpty
                ? Center(
                    child: Text(
                      _scanning ? '' : '未发现重复文件。点击「开始查重」开始全盘分层扫描。',
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
                  )
                : ListView.separated(
                    itemCount: _groups.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 8),
                    itemBuilder: (context, index) => _buildGroupCard(scheme, _groups[index], index),
                  ),
          ),
          if (_groups.isNotEmpty) ...[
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
                        '已选择 ${_selected.length} 个副本，预计释放 ${formatBytes(selectedBytes)}。默认每组保留第一个文件，删除默认移入系统回收站。',
                        style: const TextStyle(fontSize: 12.5),
                      ),
                    ),
                    const SizedBox(width: 12),
                    FilledButton.icon(
                      onPressed: _acting || _selected.isEmpty ? null : _trashSelected,
                      icon: const Icon(Icons.delete_outline, size: 18),
                      label: Text('移入回收站（${formatBytes(selectedBytes)}）'),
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

  Widget _buildGroupCard(ColorScheme scheme, DuplicateGroup group, int index) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(14, 10, 14, 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text('分组 #${index + 1}', style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600)),
                const SizedBox(width: 8),
                Text('${group.files.length} 个相同文件 · 每个 ${formatBytes(group.size)} · 可释放 ${formatBytes(group.wastedBytes)}',
                    style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant)),
                const Spacer(),
                Text(group.hash.substring(0, group.hash.length.clamp(0, 12)),
                    style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant, fontFamily: 'Consolas')),
              ],
            ),
            const SizedBox(height: 4),
            for (final file in group.files)
              Row(
                children: [
                  Checkbox(
                    value: _selected.contains(file.path),
                    visualDensity: VisualDensity.compact,
                    onChanged: _acting
                        ? null
                        : (v) => setState(() {
                              if (v == true) {
                                _selected.add(file.path);
                              } else {
                                _selected.remove(file.path);
                              }
                            }),
                  ),
                  Expanded(
                    child: Text(file.path,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 12.5, fontFamily: 'Consolas', color: scheme.onSurface)),
                  ),
                  const SizedBox(width: 10),
                  Text(formatTimestamp(file.modifiedMs), style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant)),
                ],
              ),
          ],
        ),
      ),
    );
  }
}
