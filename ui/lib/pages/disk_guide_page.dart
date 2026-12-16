import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../core/disk_scope.dart';
import '../core/native_engine.dart';
import '../models/module_models.dart';
import '../models/scan_models.dart';
import 'module_common.dart';

class DiskGuidePage extends StatefulWidget {
  const DiskGuidePage({super.key});

  @override
  State<DiskGuidePage> createState() => _DiskGuidePageState();
}

class _DiskGuidePageState extends State<DiskGuidePage> {
  List<DriveInfo> _drives = const [];
  String? _selectedPath;
  String? _error;

  @override
  void initState() {
    super.initState();
    _loadDrives();
  }

  void _loadDrives() {
    try {
      final decoded = jsonDecode(NativeEngine.instance.listDrivesJson());
      final drives = decoded is List
          ? decoded.whereType<Map<String, dynamic>>().map(DriveInfo.fromJson).toList(growable: false)
          : <DriveInfo>[];
      setState(() {
        _drives = drives;
        if (drives.isEmpty) {
          _selectedPath = null;
        } else if (_selectedPath == null || !drives.any((d) => d.path == _selectedPath)) {
          _selectedPath = drives.first.path;
        }
        _error = null;
      });
      DiskScope.diskRoot.value = _selectedPath;
    } catch (e) {
      setState(() => _error = '读取磁盘信息失败：$e');
    }
  }

  DriveInfo? get _selected {
    for (final d in _drives) {
      if (d.path == _selectedPath) return d;
    }
    return null;
  }

  String _kindLabel(String kind) => switch (kind) {
        'fixed' => '本地磁盘',
        'removable' => '可移动磁盘',
        'network' => '网络磁盘',
        _ => '其他',
      };

  String _driveTitle(DriveInfo d) {
    final trimmed = d.name.replaceAll(RegExp(r'[\\/]+$'), '');
    final base = trimmed.isEmpty ? d.path : trimmed;
    return d.label.isEmpty ? base : '$base（${d.label}）';
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ModuleToolbar(
            title: '磁盘选择与用户使用指引',
            subtitle: '查看本机磁盘 / 分区的容量占用，按下方指引选择对应模块扫描并清理。',
            actions: [
              OutlinedButton.icon(
                onPressed: _loadDrives,
                icon: const Icon(Icons.refresh, size: 18),
                label: const Text('刷新磁盘信息'),
              ),
            ],
          ),
          const SizedBox(height: 12),
          if (_error != null) moduleBanner(scheme, _error!, isError: true),
          Expanded(
            child: ListView(
              children: [
                _sectionTitle(scheme, '磁盘与分区'),
                const SizedBox(height: 8),
                if (_drives.isEmpty)
                  Card(
                    child: Padding(
                      padding: const EdgeInsets.all(20),
                      child: Text('未检测到可用磁盘。', style: TextStyle(color: scheme.onSurfaceVariant)),
                    ),
                  )
                else
                  Wrap(
                    spacing: 12,
                    runSpacing: 12,
                    children: [for (final d in _drives) _driveCard(scheme, d)],
                  ),
                if (_selected != null) ...[
                  const SizedBox(height: 10),
                  _selectedDetail(scheme, _selected!),
                ],
                const SizedBox(height: 20),
                _sectionTitle(scheme, '用户使用指引'),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 12,
                  runSpacing: 12,
                  children: [
                    _guideCard(
                      scheme,
                      '①',
                      '查看磁盘占用',
                      '上方卡片展示本机磁盘 / 分区的已用与可用空间。点击任意磁盘将其设为当前扫描磁盘：开发包缓存、历史安装包、重复文件会只扫描该磁盘；卸载残留与编译链 / 驱动属于系统级检测，不受磁盘选择影响。',
                    ),
                    _guideCard(
                      scheme,
                      '②',
                      '按模块扫描',
                      '开发包缓存：uv / pip / conda / npm / cargo / HuggingFace / Ollama 等，优先调用工具原生查询与清理命令。\n'
                          '历史安装包：Downloads / Desktop 中超过 30 天的安装包，做后缀与文件魔数双重校验。\n'
                          '重复文件：三级漏斗 BLAKE3 查重，默认每组保留第一个文件。\n'
                          '卸载残留：对照已安装软件白名单，结果仅为疑似，默认不勾选。\n'
                          '编译链与驱动：多版本 MSVC / SDK / CUDA / rustup / 旧驱动（Linux 含旧内核），只标记旧版并给出命令或引导。',
                    ),
                    _guideCard(
                      scheme,
                      '③',
                      '勾选并执行清理',
                      '在列表中勾选要清理的项目，底部会实时汇总“已选择 N 项，预计释放 X GB”。'
                          '点击「移入回收站」或「原生清理」即可执行；移入回收站的内容可从系统回收站还原。'
                          '驱动等系统级清理会请求管理员授权，由独立 helper 执行。多个模块可以同时扫描，切走再切回进度与结果都会保留。',
                    ),
                    _guideCard(
                      scheme,
                      '④',
                      '查看记录与支持项目',
                      '每次清理与提权操作都会写入「操作日志」（JSON Lines 格式），可随时回看。'
                          '左下角「支持项目」是安静的捐赠入口：不弹窗催捐，也不锁定任何功能。',
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                _safetyCard(scheme),
                const SizedBox(height: 8),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _sectionTitle(ColorScheme scheme, String text) {
    return Row(
      children: [
        Container(width: 4, height: 15, decoration: BoxDecoration(color: scheme.primary, borderRadius: BorderRadius.circular(2))),
        const SizedBox(width: 8),
        Text(text, style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w700)),
      ],
    );
  }

  Widget _driveCard(ColorScheme scheme, DriveInfo d) {
    final selected = d.path == _selectedPath;
    return SizedBox(
      width: 320,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: () => setState(() {
            _selectedPath = d.path;
            DiskScope.diskRoot.value = d.path;
          }),
          child: Card(
            margin: EdgeInsets.zero,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(12),
              side: BorderSide(
                color: selected ? scheme.primary : scheme.outlineVariant.withValues(alpha: 0.6),
                width: selected ? 1.6 : 1,
              ),
            ),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Icon(Icons.storage_outlined, size: 19, color: selected ? scheme.primary : scheme.onSurfaceVariant),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(_driveTitle(d),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w700)),
                      ),
                      if (selected)
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                          decoration: BoxDecoration(color: scheme.primaryContainer, borderRadius: BorderRadius.circular(4)),
                          child: Text('已选中', style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.w600, color: scheme.onPrimaryContainer)),
                        ),
                    ],
                  ),
                  const SizedBox(height: 6),
                  Text(
                    [d.path, if (d.fs.isNotEmpty) d.fs, _kindLabel(d.kind)].join(' · '),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant),
                  ),
                  const SizedBox(height: 10),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(3),
                    child: LinearProgressIndicator(
                      value: d.usageRatio,
                      minHeight: 6,
                      backgroundColor: scheme.surfaceContainerHighest,
                      valueColor: AlwaysStoppedAnimation<Color>(
                        d.usageRatio >= 0.9 ? scheme.error : (d.usageRatio >= 0.75 ? const Color(0xFFC9922E) : scheme.primary),
                      ),
                    ),
                  ),
                  const SizedBox(height: 8),
                  Row(
                    children: [
                      Text('已用 ${formatBytes(d.used)}', style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          '可用 ${formatBytes(d.free)} / 共 ${formatBytes(d.total)}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          textAlign: TextAlign.right,
                          style: TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _selectedDetail(ColorScheme scheme, DriveInfo d) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(18, 12, 18, 12),
        child: Row(
          children: [
            Icon(Icons.info_outline, size: 18, color: scheme.primary),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                '当前选中：${d.path}（${_kindLabel(d.kind)}${d.fs.isEmpty ? '' : ' · ${d.fs}'}） · '
                '已用 ${formatBytes(d.used)}（${(d.usageRatio * 100).toStringAsFixed(1)}%） · '
                '可用 ${formatBytes(d.free)} / 总计 ${formatBytes(d.total)}',
                style: const TextStyle(fontSize: 12.5),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _guideCard(ColorScheme scheme, String index, String title, String body) {
    return SizedBox(
      width: 472,
      child: Card(
        margin: EdgeInsets.zero,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    width: 24,
                    height: 24,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(color: scheme.secondaryContainer, shape: BoxShape.circle),
                    child: Text(index, style: TextStyle(fontSize: 13, fontWeight: FontWeight.w700, color: scheme.onSecondaryContainer)),
                  ),
                  const SizedBox(width: 8),
                  Text(title, style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w700)),
                ],
              ),
              const SizedBox(height: 8),
              Text(body, style: const TextStyle(fontSize: 12.5, height: 1.65)),
            ],
          ),
        ),
      ),
    );
  }

  Widget _safetyCard(ColorScheme scheme) {
    const lines = [
      '系统核心目录（System32 / SysWOW64 / WinSxS、/usr/bin、/etc 等）在引擎底层硬编码禁止触碰。',
      '遍历与查重严格跳过符号链接、目录联接 / 重解析点，不把硬链接当作重复文件删除。',
      '主程序始终以普通用户权限运行，系统级清理只通过独立 helper（UAC / pkexec）按需提权。',
      '清理默认移入系统回收站，可从回收站还原；卸载残留仅是“疑似”，请确认后再清理。',
    ];
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(18, 14, 18, 14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(Icons.shield_outlined, size: 18, color: scheme.primary),
                const SizedBox(width: 8),
                const Text('安全说明', style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w700)),
              ],
            ),
            const SizedBox(height: 8),
            for (final line in lines)
              Padding(
                padding: const EdgeInsets.only(bottom: 5),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(Icons.check_circle_outline, size: 15, color: scheme.primary),
                    const SizedBox(width: 8),
                    Expanded(child: Text(line, style: const TextStyle(fontSize: 12.5, height: 1.5))),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
  }
}
