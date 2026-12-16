import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/engine_service.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class OrphansPage extends StatefulWidget {
  const OrphansPage({super.key});

  @override
  State<OrphansPage> createState() => _OrphansPageState();
}

class _OrphansPageState extends State<OrphansPage> {
  late final EngineService _service;
  StreamSubscription<Map<String, dynamic>>? _sub;
  bool _scanning = false;
  int _freedBytes = 0;
  bool _acting = false;
  int _done = 0;
  int _total = 0;
  String _current = '';
  String? _error;
  String? _notice;
  List<OrphanItem> _items = const [];
  int _installedCount = 0;
  int _candidates = 0;
  final Set<String> _selected = <String>{};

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
          setState(() {
            _acting = false;
            _notice = describeActionDone(e);
            _freedBytes = isDryRunEvent(e) ? 0 : (e['freed_bytes'] as num?)?.toInt() ?? 0;
          });
          if (!dryRun) _scan();
        } else {
          final raw = e['items'] as List<dynamic>? ?? const [];
          final items = raw.whereType<Map<String, dynamic>>().map(OrphanItem.fromJson).toList(growable: false);
          setState(() {
            _scanning = false;
            _items = items;
            _installedCount = (e['installed_count'] as num?)?.toInt() ?? 0;
            _candidates = (e['candidates'] as num?)?.toInt() ?? 0;
            _selected.clear();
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
    setState(() {
      _scanning = true;
      _acting = false;
      _error = null;
      _notice = null;
      _freedBytes = 0;
      _done = 0;
      _total = 0;
      _current = '';
      _items = const [];
      _selected.clear();
    });
    _service.start('orphans', {'min_age_days': 30});
  }

  void _trashSelected() {
    final paths = _items.where((i) => _selected.contains(i.path)).map((i) => i.path).toList();
    if (paths.isEmpty) return;
    setState(() {
      _acting = true;
      _notice = null;
      _error = null;
    });
    _service.start('trash', {'paths': paths});
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final selectedItems = _items.where((i) => _selected.contains(i.path)).toList();
    final selectedBytes = selectedItems.fold<int>(0, (sum, i) => sum + i.bytes);
    final totalBytes = _items.fold<int>(0, (sum, i) => sum + i.bytes);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '卸载残留（疑似）',
            subtitle: '系统级检测（固定扫描用户配置目录，不受首页磁盘选择影响）：先采集已安装软件白名单，再扫描 AppData / ProgramData'
                '（Linux 为 ~/.config、~/.local/share）；未命中白名单、无关联运行进程且超过 30 天无写入的目录标记为疑似残留。',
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
                  label: const Text('扫描残留'),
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
                        Text(_acting ? '正在移入回收站…' : '正在比对白名单并统计目录体积…',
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
          if (!_scanning && (_items.isNotEmpty || _candidates > 0))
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
                          moduleStat('已安装软件', '$_installedCount 个'),
                          moduleStat('检查目录', '$_candidates 个'),
                          moduleStat('疑似残留', '${_items.length} 个'),
                          moduleStat('合计体积', formatBytes(totalBytes)),
                        ],
                      ),
                    ),
                    TextButton(
                      onPressed: _items.isEmpty ? null : () => setState(() => _selected.addAll(_items.map((i) => i.path))),
                      child: const Text('全选'),
                    ),
                    TextButton(
                      onPressed: _items.isEmpty ? null : () => setState(_selected.clear),
                      child: const Text('清空选择'),
                    ),
                  ],
                ),
              ),
            ),
          Expanded(
            child: _items.isEmpty
                ? Center(
                    child: Text(
                      _scanning ? '' : '未发现疑似残留目录。点击「扫描残留」开始检测。',
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
                  )
                : ListView.separated(
                    itemCount: _items.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 6),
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
                        '“疑似残留”仅代表未命中白名单且长期未写入，请逐个确认后再操作。已选择 ${selectedItems.length} 项，预计释放 ${formatBytes(selectedBytes)}，默认移入系统回收站。',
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

  Widget _buildItemCard(ColorScheme scheme, OrphanItem item) {
    final selected = _selected.contains(item.path);
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(8, 6, 14, 6),
        child: Row(
          children: [
            Checkbox(
              value: selected,
              onChanged: _acting
                  ? null
                  : (v) => setState(() {
                        if (v == true) {
                          _selected.add(item.path);
                        } else {
                          _selected.remove(item.path);
                        }
                      }),
            ),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text(item.name, style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                      const SizedBox(width: 8),
                      Text('${item.ageDays} 天无写入 · ${item.files} 个文件',
                          style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant)),
                    ],
                  ),
                  Text(item.path,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant, fontFamily: 'Consolas')),
                ],
              ),
            ),
            const SizedBox(width: 12),
            Column(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                Text(formatBytes(item.bytes), style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                Text(formatTimestamp(item.lastModifiedMs), style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
