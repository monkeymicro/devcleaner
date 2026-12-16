import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/disk_scope.dart';
import '../core/engine_service.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class InstallerPage extends StatefulWidget {
  const InstallerPage({super.key});

  @override
  State<InstallerPage> createState() => _InstallerPageState();
}

class _InstallerPageState extends State<InstallerPage> {
  late EngineService _service;
  StreamSubscription<Map<String, dynamic>>? _sub;
  String? _scanRoot;
  bool _scanning = false;
  int _freedBytes = 0;
  bool _acting = false;
  int _minAgeDays = 30;
  int _scannedFiles = 0;
  String _current = '';
  String? _error;
  String? _notice;
  List<InstallerItem> _items = const [];
  int _scannedTotal = 0;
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
        setState(() {
          _current = e['current'] as String? ?? '';
          _scannedFiles = (e['scanned'] as num?)?.toInt() ?? _scannedFiles;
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
          final items = raw.whereType<Map<String, dynamic>>().map(InstallerItem.fromJson).toList(growable: false);
          setState(() {
            _scanning = false;
            _items = items;
            _scannedTotal = (e['scanned_files'] as num?)?.toInt() ?? 0;
            _selected
              ..clear()
              ..addAll(items.map((i) => i.path));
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
      _scannedFiles = 0;
      _current = '';
      _items = const [];
      _selected.clear();
    });
    _service.start('installers', {
      'min_age_days': _minAgeDays,
      if (diskRoot != null && diskRoot.isNotEmpty) 'dirs': [diskRoot],
    });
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
    final selectedBytes = selectedItems.fold<int>(0, (sum, i) => sum + i.size);
    final totalBytes = _items.fold<int>(0, (sum, i) => sum + i.size);
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '历史安装包（递归扫描所选磁盘）',
            subtitle: '扫描范围：${DiskScope.label}（在首页「磁盘选择」切换）。匹配 .exe / .msi / .deb / .AppImage / .tar.gz 等后缀并校验文件魔数，'
                '默认只保留超过 $_minAgeDays 天未修改的文件，跳过 Windows / Program Files 等系统目录。',
            actions: [
              DropdownButton<int>(
                value: _minAgeDays,
                underline: const SizedBox.shrink(),
                onChanged: _scanning || _acting ? null : (v) => setState(() => _minAgeDays = v ?? 30),
                items: const [7, 30, 90, 180]
                    .map((d) => DropdownMenuItem(value: d, child: Text('超过 $d 天', style: const TextStyle(fontSize: 13))))
                    .toList(),
              ),
              const SizedBox(width: 10),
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
                  label: const Text('扫描安装包'),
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
                        Text(_acting ? '正在移入回收站…' : '正在扫描并按魔数校验…',
                            style: TextStyle(fontWeight: FontWeight.w600, color: scheme.primary)),
                        const Spacer(),
                        if (!_acting) Text('已扫描 $_scannedFiles 个文件', style: const TextStyle(fontSize: 12)),
                      ],
                    ),
                    const SizedBox(height: 10),
                    const LinearProgressIndicator(borderRadius: BorderRadius.all(Radius.circular(2)), minHeight: 4),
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
          if (!_scanning && _items.isNotEmpty)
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
                          moduleStat('符合条件', '${_items.length} 个'),
                          moduleStat('合计体积', formatBytes(totalBytes)),
                          moduleStat('已扫描文件', '$_scannedTotal'),
                        ],
                      ),
                    ),
                    TextButton(
                      onPressed: () => setState(() => _selected.addAll(_items.map((i) => i.path))),
                      child: const Text('全选'),
                    ),
                    TextButton(
                      onPressed: () => setState(_selected.clear),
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
                      _scanning ? '' : '未发现符合条件的旧安装包。',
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
                        '已选择 ${selectedItems.length} 个安装包，预计可释放 ${formatBytes(selectedBytes)}。默认移入系统回收站。',
                        style: const TextStyle(fontSize: 12.5),
                      ),
                    ),
                    const SizedBox(width: 12),
                    FilledButton.icon(
                      onPressed: _acting || selectedItems.isEmpty ? null : _trashSelected,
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

  Widget _buildItemCard(ColorScheme scheme, InstallerItem item) {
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
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: scheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(item.kind.toUpperCase(), style: const TextStyle(fontSize: 10.5, fontWeight: FontWeight.w600)),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(item.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 13)),
                  Text(item.path,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant, fontFamily: 'Consolas')),
                ],
              ),
            ),
            const SizedBox(width: 12),
            Column(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                Text(formatBytes(item.size), style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600)),
                Text('${item.ageDays} 天未修改 · ${formatTimestamp(item.modifiedMs)}',
                    style: TextStyle(fontSize: 11, color: scheme.onSurfaceVariant)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
