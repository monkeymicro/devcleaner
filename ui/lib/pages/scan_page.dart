import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/scanner_service.dart';
import '../models/scan_models.dart';

class ScanPage extends StatefulWidget {
  const ScanPage({super.key});

  @override
  State<ScanPage> createState() => _ScanPageState();
}

class _ScanPageState extends State<ScanPage> {
  late final ScannerService _service;
  late final TextEditingController _rootController;
  StreamSubscription<ScanEvent>? _subscription;

  bool _scanning = false;
  bool _cancelRequested = false;
  ScanProgress? _progress;
  ScanNode? _root;
  ScanSummary? _summary;
  String? _error;
  String? _notice;
  String _engineVersion = '';

  final Set<String> _selectedPaths = <String>{};
  final Map<String, ScanNode> _index = <String, ScanNode>{};
  final Set<String> _expanded = <String>{};

  @override
  void initState() {
    super.initState();
    _service = ScannerService();
    try {
      _engineVersion = _service.engineVersion;
      _rootController = TextEditingController(text: _service.defaultScanRoot);
    } catch (e) {
      _engineVersion = '';
      _rootController = TextEditingController(text: '');
      _error = '加载清理引擎失败：$e';
    }
    _subscription = _service.events.listen(_onEvent);
  }

  @override
  void dispose() {
    _subscription?.cancel();
    _service.dispose();
    _rootController.dispose();
    super.dispose();
  }

  void _onEvent(ScanEvent event) {
    if (!mounted) return;
    switch (event) {
      case ScanProgressEvent(:final progress):
        setState(() {
          _progress = progress;
          _scanning = true;
        });
        break;
      case ScanDoneEvent(:final root, :final summary):
        final index = <String, ScanNode>{};
        for (final node in root.walk()) {
          index[node.path] = node;
        }
        setState(() {
          _scanning = false;
          _cancelRequested = false;
          _root = root;
          _summary = summary;
          _error = null;
          _notice = null;
          _index
            ..clear()
            ..addAll(index);
          _selectedPaths.clear();
          _expanded
            ..clear()
            ..add(root.path);
        });
        break;
      case ScanCancelledEvent():
        setState(() {
          _scanning = false;
          _cancelRequested = false;
          _notice = '扫描已取消，未保留本次结果。';
        });
        break;
      case ScanErrorEvent(:final message):
        setState(() {
          _scanning = false;
          _cancelRequested = false;
          _error = message;
        });
        break;
    }
  }

  void _startScan() {
    final root = _rootController.text.trim();
    if (root.isEmpty) {
      setState(() => _error = '请输入要扫描的目录路径');
      return;
    }
    setState(() {
      _scanning = true;
      _cancelRequested = false;
      _progress = const ScanProgress(files: 0, dirs: 0, bytes: 0, current: '');
      _root = null;
      _summary = null;
      _error = null;
      _notice = null;
      _selectedPaths.clear();
      _index.clear();
      _expanded.clear();
    });
    final code = _service.start(root);
    if (code != 0) {
      setState(() {
        _scanning = false;
        _error = '无法启动扫描（错误码 $code）';
      });
    }
  }

  void _cancelScan() {
    _cancelRequested = true;
    _service.cancel();
    setState(() {});
  }

  bool _isSelected(ScanNode node) => _selectedPaths.contains(node.path);

  bool _isPartial(ScanNode node) {
    for (final child in node.children) {
      if (_isSelected(child) || _isPartial(child)) return true;
    }
    return false;
  }

  void _toggleNode(ScanNode node, bool? value) {
    setState(() {
      if (value == true) {
        // Selecting a folder covers its whole subtree: drop descendant entries.
        for (final d in node.walk()) {
          _selectedPaths.remove(d.path);
        }
        _selectedPaths.add(node.path);
      } else if (value == false) {
        for (final d in node.walk()) {
          _selectedPaths.remove(d.path);
        }
      } else {
        // Partial -> treat as select all.
        for (final d in node.walk()) {
          _selectedPaths.remove(d.path);
        }
        _selectedPaths.add(node.path);
      }
    });
  }

  void _selectAll() {
    final root = _root;
    if (root == null) return;
    setState(() {
      _selectedPaths
        ..clear()
        ..add(root.path);
    });
  }

  void _clearSelection() {
    setState(_selectedPaths.clear);
  }

  int get _selectedBytes {
    var total = 0;
    for (final path in _selectedPaths) {
      total += _index[path]?.size ?? 0;
    }
    return total;
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _buildPathBar(scheme),
          const SizedBox(height: 14),
          if (_scanning) _buildProgressCard(scheme),
          if (_error != null) _buildBanner(scheme, _error!, isError: true),
          if (_notice != null) _buildBanner(scheme, _notice!, isError: false),
          if (!_scanning && _root == null && _error == null && _notice == null) Expanded(child: _buildEmptyState(scheme)),
          if (_root != null) ...[
            _buildResultHeader(scheme, _root!),
            const SizedBox(height: 10),
            Expanded(child: _buildTreeCard(scheme, _root!)),
          ],
          if (!_scanning && _root == null && (_error != null || _notice != null)) const Spacer(),
          if (_root != null) ...[
            const SizedBox(height: 12),
            _buildActionBar(scheme),
          ],
        ],
      ),
    );
  }

  Widget _buildPathBar(ColorScheme scheme) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 12, 12),
        child: Row(
          children: [
            Expanded(
              child: TextField(
                controller: _rootController,
                enabled: !_scanning,
                decoration: InputDecoration(
                  labelText: '扫描目录',
                  prefixIcon: const Icon(Icons.folder_outlined, size: 20),
                  isDense: true,
                  border: const OutlineInputBorder(),
                  helperText: _engineVersion.isEmpty ? null : '引擎核心 v$_engineVersion · 仅扫描目录占用，不修改任何文件',
                ),
                onSubmitted: (_) {
                  if (!_scanning) _startScan();
                },
              ),
            ),
            const SizedBox(width: 12),
            if (_scanning)
              FilledButton.tonalIcon(
                onPressed: _cancelRequested ? null : _cancelScan,
                icon: const Icon(Icons.stop_circle_outlined, size: 18),
                label: Text(_cancelRequested ? '正在停止…' : '取消扫描'),
              )
            else
              FilledButton.icon(
                onPressed: _startScan,
                icon: const Icon(Icons.radar, size: 18),
                label: const Text('开始扫描'),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildProgressCard(ColorScheme scheme) {
    final p = _progress;
    return Card(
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
                Text('正在扫描…', style: TextStyle(fontWeight: FontWeight.w600, color: scheme.primary)),
                const Spacer(),
                Text('多线程遍历 · 已跳过符号链接与受保护系统目录',
                    style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant)),
              ],
            ),
            const SizedBox(height: 10),
            LinearProgressIndicator(
              borderRadius: BorderRadius.circular(2),
              minHeight: 4,
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 26,
              runSpacing: 6,
              children: [
                _stat('已发现文件', '${p?.files ?? 0}'),
                _stat('目录', '${p?.dirs ?? 0}'),
                _stat('已发现体积', formatBytes(p?.bytes ?? 0)),
              ],
            ),
            const SizedBox(height: 8),
            Row(
              children: [
                Icon(Icons.subdirectory_arrow_right, size: 15, color: scheme.onSurfaceVariant),
                const SizedBox(width: 4),
                Expanded(
                  child: Text(
                    (p?.current.isEmpty ?? true) ? '准备中…' : p!.current,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 12, color: scheme.onSurfaceVariant),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _stat(String label, String value) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text('$label ', style: const TextStyle(fontSize: 12.5, color: Colors.black54)),
        Text(value, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600)),
      ],
    );
  }

  Widget _buildBanner(ColorScheme scheme, String text, {required bool isError}) {
    final bg = isError ? scheme.errorContainer : scheme.secondaryContainer;
    final fg = isError ? scheme.onErrorContainer : scheme.onSecondaryContainer;
    return Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(10)),
      child: Row(
        children: [
          Icon(isError ? Icons.error_outline : Icons.info_outline, size: 18, color: fg),
          const SizedBox(width: 8),
          Expanded(child: Text(text, style: TextStyle(color: fg, fontSize: 13))),
        ],
      ),
    );
  }

  Widget _buildEmptyState(ColorScheme scheme) {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: Card(
          child: Padding(
            padding: const EdgeInsets.all(28),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(Icons.shield_outlined, color: scheme.primary),
                    const SizedBox(width: 8),
                    Text('安全扫描说明', style: Theme.of(context).textTheme.titleMedium),
                  ],
                ),
                const SizedBox(height: 14),
                const Text(
                  '输入任意目录后点击「开始扫描」，引擎会以多线程方式遍历并实时回传进度，结束后展示可勾选的目录树，方便你定位占用空间最大的位置。',
                  style: TextStyle(height: 1.6, fontSize: 13.5),
                ),
                const SizedBox(height: 14),
                for (final line in const [
                  '硬编码黑名单：System32 / SysWOW64 / WinSxS、/usr/bin、/etc 等系统核心目录绝不触碰',
                  '遍历时严格跳过符号链接、目录联接与其他重解析点',
                  '当前阶段只读扫描，不删除、不移动任何文件',
                ])
                  Padding(
                    padding: const EdgeInsets.only(bottom: 8),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Icon(Icons.check_circle_outline, size: 16, color: scheme.primary),
                        const SizedBox(width: 8),
                        Expanded(child: Text(line, style: const TextStyle(fontSize: 13, height: 1.5))),
                      ],
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildResultHeader(ColorScheme scheme, ScanNode root) {
    final summary = _summary;
    final selectedCount = _selectedPaths.length;
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(18, 12, 12, 12),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    root.path,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600),
                  ),
                  const SizedBox(height: 4),
                  Wrap(
                    spacing: 16,
                    runSpacing: 2,
                    children: [
                      Text('总占用 ${formatBytes(root.size)}',
                          style: TextStyle(fontSize: 12.5, color: scheme.onSurfaceVariant)),
                      Text('文件 ${root.files} · 目录 ${root.subdirs}',
                          style: TextStyle(fontSize: 12.5, color: scheme.onSurfaceVariant)),
                      if (summary != null)
                        Text('耗时 ${(summary.elapsedMs / 1000).toStringAsFixed(2)} s',
                            style: TextStyle(fontSize: 12.5, color: scheme.onSurfaceVariant)),
                      if (summary != null && summary.errors > 0)
                        Text('无法访问 ${summary.errors} 处',
                            style: TextStyle(fontSize: 12.5, color: scheme.error)),
                      if (summary != null && summary.truncated)
                        Text('目录树仅展示体积最大的部分目录（已截断，总量统计完整）',
                            style: TextStyle(fontSize: 12.5, color: scheme.tertiary)),
                    ],
                  ),
                ],
              ),
            ),
            TextButton(onPressed: _selectAll, child: const Text('全选')),
            TextButton(onPressed: selectedCount == 0 ? null : _clearSelection, child: const Text('清空选择')),
          ],
        ),
      ),
    );
  }

  Widget _buildTreeCard(ColorScheme scheme, ScanNode root) {
    return Card(
      clipBehavior: Clip.antiAlias,
      child: Column(
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
            decoration: BoxDecoration(
              color: scheme.surfaceContainerLow,
              border: Border(bottom: BorderSide(color: scheme.outlineVariant.withValues(alpha: 0.5))),
            ),
            child: Row(
              children: [
                const SizedBox(width: 64),
                const Expanded(flex: 5, child: Text('名称', style: TextStyle(fontSize: 12, color: Colors.black54))),
                const Expanded(
                    flex: 2,
                    child: Text('体积', textAlign: TextAlign.right, style: TextStyle(fontSize: 12, color: Colors.black54))),
                const SizedBox(width: 24),
                const Expanded(
                    flex: 2,
                    child: Text('文件数', textAlign: TextAlign.right, style: TextStyle(fontSize: 12, color: Colors.black54))),
                const SizedBox(width: 36),
              ],
            ),
          ),
          Expanded(
            child: ListView(
              padding: const EdgeInsets.symmetric(vertical: 4),
              children: [_buildNode(scheme, root, 0)],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildNode(ColorScheme scheme, ScanNode node, int depth) {
    final hasChildren = node.children.isNotEmpty;
    final expanded = _expanded.contains(node.path);
    final selected = _isSelected(node);
    final partial = !selected && _isPartial(node);
    final bool? effectiveValue = selected ? true : (partial ? null : false);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        InkWell(
          onTap: hasChildren
              ? () => setState(() {
                    if (expanded) {
                      _expanded.remove(node.path);
                    } else {
                      _expanded.add(node.path);
                    }
                  })
              : null,
          child: Container(
            height: 36,
            padding: EdgeInsets.only(left: 8.0 + depth * 18, right: 8),
            child: Row(
              children: [
                SizedBox(
                  width: 24,
                  child: hasChildren
                      ? Icon(expanded ? Icons.keyboard_arrow_down : Icons.keyboard_arrow_right,
                          size: 18, color: scheme.onSurfaceVariant)
                      : null,
                ),
                SizedBox(
                  width: 32,
                  child: Checkbox(
                    value: effectiveValue,
                    tristate: true,
                    visualDensity: VisualDensity.compact,
                    materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    onChanged: (v) => _toggleNode(node, effectiveValue == true ? false : true),
                  ),
                ),
                Icon(hasChildren ? Icons.folder_outlined : Icons.insert_drive_file_outlined,
                    size: 16, color: hasChildren ? const Color(0xFFC9922E) : scheme.onSurfaceVariant),
                const SizedBox(width: 6),
                Expanded(
                  flex: 5,
                  child: Text(
                    node.name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 13, fontWeight: hasChildren ? FontWeight.w500 : FontWeight.w400),
                  ),
                ),
                Expanded(
                  flex: 2,
                  child: Text(
                    formatBytes(node.size),
                    textAlign: TextAlign.right,
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                      color: node.size == 0 ? scheme.onSurfaceVariant : scheme.onSurface,
                    ),
                  ),
                ),
                const SizedBox(width: 24),
                Expanded(
                  flex: 2,
                  child: Text(
                    '${node.files}',
                    textAlign: TextAlign.right,
                    style: TextStyle(fontSize: 12.5, color: scheme.onSurfaceVariant),
                  ),
                ),
                const SizedBox(width: 36),
              ],
            ),
          ),
        ),
        if (hasChildren && expanded)
          for (final child in node.children) _buildNode(scheme, child, depth + 1),
      ],
    );
  }

  Widget _buildActionBar(ColorScheme scheme) {
    final count = _selectedPaths.length;
    final bytes = _selectedBytes;
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(18, 10, 14, 10),
        child: Row(
          children: [
            Icon(Icons.info_outline, size: 17, color: scheme.onSurfaceVariant),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                count == 0
                    ? '勾选需要清理的目录；清理执行能力将在后续阶段接入（默认移入回收站）。'
                    : '已选择 $count 项，预计可释放 ${formatBytes(bytes)}。清理执行能力将在后续阶段接入。',
                style: const TextStyle(fontSize: 12.5),
              ),
            ),
            const SizedBox(width: 12),
            Tooltip(
              message: '清理执行能力将在后续阶段接入',
              child: FilledButton.icon(
                onPressed: null,
                icon: const Icon(Icons.delete_sweep_outlined, size: 18),
                label: Text(count == 0 ? '清理所选' : '清理所选（${formatBytes(bytes)}）'),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
