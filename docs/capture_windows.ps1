# Captures real Windows app screenshots into docs/screenshots/.
# Requires the Release build at ui/build/windows/x64/runner/Release.
param(
  [string]$Exe = "D:\WorkSpace\devcleaner\ui\build\windows\x64\runner\Release\devcleaner_ui.exe",
  [string]$OutDir = "D:\WorkSpace\devcleaner\docs\screenshots"
)

$src = @'
using System;
using System.Runtime.InteropServices;
public static class WinShot {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT pt);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
}
'@
Add-Type -TypeDefinition $src
Add-Type -AssemblyName System.Drawing
[WinShot]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function FocusApp([IntPtr]$h) {
  $fgThread = [WinShot]::GetWindowThreadProcessId([WinShot]::GetForegroundWindow(), [ref]0)
  $curThread = [WinShot]::GetCurrentThreadId()
  [WinShot]::AttachThreadInput($curThread, $fgThread, $true) | Out-Null
  [WinShot]::ShowWindow($h, 6) | Out-Null; Start-Sleep -Milliseconds 200
  [WinShot]::ShowWindow($h, 9) | Out-Null
  [WinShot]::BringWindowToTop($h) | Out-Null
  [WinShot]::SetWindowPos($h, [IntPtr](-1), 20, 20, 1600, 1000, 0x0004) | Out-Null
  [WinShot]::SetWindowPos($h, [IntPtr](-2), 20, 20, 1600, 1000, 0x0004) | Out-Null
  [WinShot]::SetForegroundWindow($h) | Out-Null
  [WinShot]::AttachThreadInput($curThread, $fgThread, $false) | Out-Null
  [WinShot]::SetWindowPos($h, [IntPtr]0, 20, 20, 1600, 1000, 0x0004) | Out-Null
  Start-Sleep -Milliseconds 300
}

function Capture([IntPtr]$h, [string]$path) {
  [WinShot+RECT]$r = New-Object WinShot+RECT
  [WinShot]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [WinShot]::PrintWindow($h, $hdc, 2) | Out-Null
  $g.ReleaseHdc($hdc)
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  Write-Host "captured $path (${w}x${hh})"
}

function ClickClient([IntPtr]$h, [int]$x, [int]$y) {
  [WinShot+POINT]$pt = New-Object WinShot+POINT
  $pt.X = $x; $pt.Y = $y
  [WinShot]::ClientToScreen($h, [ref]$pt) | Out-Null
  [WinShot]::SetCursorPos($pt.X, $pt.Y) | Out-Null
  Start-Sleep -Milliseconds 80
  [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 60
  [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 500
}

$p = Start-Process -FilePath $Exe -PassThru
for ($i = 0; $i -lt 50; $i++) {
  Start-Sleep -Milliseconds 300
  $p.Refresh()
  if ($p.MainWindowHandle -ne 0) { break }
}
$h = $p.MainWindowHandle
if ($h -eq 0) { throw "app window not found" }

# Bring to foreground reliably, then size to 1600x1000 physical (1280x800 logical at 125%).
FocusApp $h
Start-Sleep -Milliseconds 1200

# 1) 磁盘选择与用户使用指引（首页）
Capture $h (Join-Path $OutDir "01-disk-guide.png")

# Sidebar item centers (physical client pixels at 1600x1000 / 125% scaling):
#   x=150, y=133 + index*53  (0 空间扫描 .. 5 编译链与驱动 .. 7 操作日志)
# Toolbar primary button center: (1459, 161)
# 2) 编译链与驱动：点击侧边栏第 6 项（index=5）再点「开始检测」
FocusApp $h
ClickClient $h 150 398
Start-Sleep -Milliseconds 900
FocusApp $h
ClickClient $h 1459 161
Start-Sleep -Milliseconds 5000
Capture $h (Join-Path $OutDir "02-toolchains.png")

# 3) 操作日志：点击侧边栏最后一项（index=7）
FocusApp $h
ClickClient $h 150 504
Start-Sleep -Milliseconds 1000
Capture $h (Join-Path $OutDir "03-operation-log.png")

Stop-Process -Id $p.Id -Force
Write-Host "done"
