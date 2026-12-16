import 'dart:io';

/// Opens an external URL in the system default browser.
/// Returns null on success or a human-readable error message.
Future<String?> openExternalUrl(String url) async {
  try {
    if (Platform.isWindows) {
      await Process.start('explorer.exe', [url], mode: ProcessStartMode.detached);
      return null;
    }
    if (Platform.isLinux) {
      final result = await Process.run('xdg-open', [url]);
      if (result.exitCode != 0) return '无法打开链接（xdg-open 退出码 ${result.exitCode}）';
      return null;
    }
    return '当前平台暂不支持打开链接';
  } catch (e) {
    return '打开链接失败：$e';
  }
}

/// Opens an existing local path with the platform's native shell:
/// - Windows: launches `.exe` files directly, reveals folders in Explorer;
/// - Linux: hands the path to `xdg-open`.
///
/// Returns null on success or a human-readable error message.
Future<String?> openLocalPath(String path) async {
  try {
    if (!FileSystemEntity.isDirectorySync(path) && !FileSystemEntity.isFileSync(path)) {
      return '路径不存在：$path';
    }
    if (Platform.isWindows) {
      final lower = path.toLowerCase();
      if (FileSystemEntity.isFileSync(path) && (lower.endsWith('.exe') || lower.endsWith('.msc'))) {
        final dir = File(path).parent.path;
        await Process.start(path, const [], mode: ProcessStartMode.detached, workingDirectory: dir);
        return null;
      }
      final target = FileSystemEntity.isDirectorySync(path) ? path : File(path).parent.path;
      await Process.start('explorer.exe', [target], mode: ProcessStartMode.detached);
      return null;
    }
    if (Platform.isLinux) {
      final result = await Process.run('xdg-open', [path]);
      if (result.exitCode != 0) return '无法打开路径（xdg-open 退出码 ${result.exitCode}）';
      return null;
    }
    return '当前平台暂不支持直接打开路径';
  } catch (e) {
    return '打开路径失败：$e';
  }
}
