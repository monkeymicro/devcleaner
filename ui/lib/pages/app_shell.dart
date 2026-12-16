import 'package:material_ui/material_ui.dart';

import '../core/native_engine.dart';
import 'coming_soon_page.dart';
import 'dev_cache_page.dart';
import 'disk_guide_page.dart';
import 'duplicates_page.dart';
import 'installer_page.dart';
import 'module_common.dart';
import 'operation_log_page.dart';
import 'orphans_page.dart';
import 'toolchain_page.dart';

class _ModuleEntry {
  const _ModuleEntry(this.title, this.subtitle, this.icon, {this.builder});
  final String title;
  final String subtitle;
  final IconData icon;
  final WidgetBuilder? builder;
}

class AppShell extends StatefulWidget {
  const AppShell({super.key});

  @override
  State<AppShell> createState() => _AppShellState();
}

class _AppShellState extends State<AppShell> {
  int _selected = 0;

  /// Pages stay mounted in an IndexedStack so switching modules never drops
  /// in-flight scans, progress, or results.
  late final List<Widget> _pages;
  String _versionLabel = '';

  @override
  void initState() {
    super.initState();
    _pages = _entries.map((e) => e.builder!(context)).toList(growable: false);
    try {
      _versionLabel = ' · v${NativeEngine.instance.version}';
    } catch (_) {
      _versionLabel = '';
    }
  }

  static final List<_ModuleEntry> _entries = [
    const _ModuleEntry('磁盘选择', '磁盘容量与用户使用指引', Icons.computer_outlined, builder: _buildDiskGuide),
    const _ModuleEntry(
      '开发包缓存',
      'uv / pip / conda / npm / cargo / HF / Ollama',
      Icons.inventory_2_outlined,
      builder: _buildDevCache,
    ),
    const _ModuleEntry(
      '历史安装包',
      'Downloads / Desktop 中超过 30 天的安装包',
      Icons.install_desktop_outlined,
      builder: _buildInstallers,
    ),
    const _ModuleEntry(
      '重复文件',
      '三级漏斗 BLAKE3 跨目录查重',
      Icons.copy_all_outlined,
      builder: _buildDuplicates,
    ),
    const _ModuleEntry(
      '卸载残留',
      '白名单比对后的孤立配置目录',
      Icons.cleaning_services_outlined,
      builder: _buildOrphans,
    ),
    const _ModuleEntry(
      '编译链与驱动',
      '多版本 CUDA / MSVC / GCC 与旧驱动',
      Icons.memory_outlined,
      builder: _buildToolchain,
    ),
    const _ModuleEntry(
      '系统缓存',
      'Windows Update / apt 缓存 / 系统日志',
      Icons.storage_outlined,
      builder: _buildSystemCache,
    ),
    const _ModuleEntry(
      '操作日志',
      '完整清理与预演记录（JSON Lines）',
      Icons.history,
      builder: _buildLog,
    ),
  ];

  static Widget _buildDiskGuide(BuildContext context) => const DiskGuidePage();
  static Widget _buildDevCache(BuildContext context) => const DevCachePage();
  static Widget _buildInstallers(BuildContext context) => const InstallerPage();
  static Widget _buildDuplicates(BuildContext context) => const DuplicatesPage();
  static Widget _buildOrphans(BuildContext context) => const OrphansPage();
  static Widget _buildToolchain(BuildContext context) => const ToolchainPage();
  static Widget _buildLog(BuildContext context) => const OperationLogPage();
  static Widget _buildSystemCache(BuildContext context) => const ComingSoonPage(
        title: '系统缓存',
        icon: Icons.storage_outlined,
        description: 'Windows Update / Winget / Chocolatey / Scoop 缓存，Linux 的 /var/cache/apt/archives、'
            '~/.cache 中体积较大的陈旧目录以及过长的 journalctl 日志。系统级操作需要独立 helper 提权执行。',
        planned: ['通用缓存路径扫描', 'helper 提权 IPC', '回收站清理', '操作日志'],
      );

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final entry = _entries[_selected];
    return Scaffold(
      body: Row(
        children: [
          Container(
            width: 232,
            decoration: BoxDecoration(
              color: Colors.white,
              border: Border(right: BorderSide(color: scheme.outlineVariant.withValues(alpha: 0.6))),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(20, 22, 20, 16),
                  child: Row(
                    children: [
                      Container(
                        width: 34,
                        height: 34,
                        decoration: BoxDecoration(
                          color: scheme.primary,
                          borderRadius: BorderRadius.circular(9),
                        ),
                        child: const Icon(Icons.cleaning_services, color: Colors.white, size: 20),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text('DevCleaner',
                                overflow: TextOverflow.ellipsis,
                                style: Theme.of(context)
                                    .textTheme
                                    .titleMedium
                                    ?.copyWith(fontWeight: FontWeight.w700)),
                            Text('开发者磁盘清理$_versionLabel',
                                overflow: TextOverflow.ellipsis,
                                style: Theme.of(context)
                                    .textTheme
                                    .labelSmall
                                    ?.copyWith(color: scheme.onSurfaceVariant)),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: ListView.builder(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    itemCount: _entries.length,
                    itemBuilder: (context, index) {
                      final e = _entries[index];
                      final selected = index == _selected;
                      return Padding(
                        padding: const EdgeInsets.symmetric(vertical: 2),
                        child: Material(
                          color: selected ? scheme.secondaryContainer : Colors.transparent,
                          borderRadius: BorderRadius.circular(8),
                          child: InkWell(
                            borderRadius: BorderRadius.circular(8),
                            onTap: () => setState(() => _selected = index),
                            child: Padding(
                              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                              child: Row(
                                children: [
                                  Icon(e.icon,
                                      size: 19,
                                      color: selected ? scheme.onSecondaryContainer : scheme.onSurfaceVariant),
                                  const SizedBox(width: 10),
                                  Expanded(
                                    child: Text(
                                      e.title,
                                      style: TextStyle(
                                        fontSize: 13.5,
                                        fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                                        color: selected ? scheme.onSecondaryContainer : scheme.onSurface,
                                      ),
                                    ),
                                  ),
                                  if (selected)
                                    Icon(Icons.chevron_right, size: 16, color: scheme.onSecondaryContainer),
                                ],
                              ),
                            ),
                          ),
                        ),
                      );
                    },
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(10, 0, 10, 14),
                  child: Material(
                    color: Colors.transparent,
                    borderRadius: BorderRadius.circular(8),
                    child: InkWell(
                      borderRadius: BorderRadius.circular(8),
                      onTap: () => showSupportDialog(context),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                        child: Row(
                          children: [
                            Icon(Icons.favorite_outline, size: 18, color: scheme.onSurfaceVariant),
                            const SizedBox(width: 10),
                            Text('支持项目',
                                style: TextStyle(fontSize: 13, color: scheme.onSurfaceVariant)),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(
                  padding: const EdgeInsets.fromLTRB(28, 18, 28, 14),
                  decoration: BoxDecoration(
                    color: Colors.white,
                    border: Border(bottom: BorderSide(color: scheme.outlineVariant.withValues(alpha: 0.6))),
                  ),
                  child: Row(
                    children: [
                      Icon(entry.icon, size: 20, color: scheme.primary),
                      const SizedBox(width: 10),
                      Text(entry.title,
                          style: Theme.of(context).textTheme.titleMedium?.copyWith(fontWeight: FontWeight.w600)),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Text(entry.subtitle,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context)
                                .textTheme
                                .bodySmall
                                ?.copyWith(color: scheme.onSurfaceVariant)),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: IndexedStack(
                    index: _selected,
                    children: _pages,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

}
