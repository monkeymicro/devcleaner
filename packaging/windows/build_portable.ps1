param(
  [Parameter(Mandatory = $true)][string]$ReleaseDir,
  [string]$Version = "0.1.1",
  [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$release = (Resolve-Path $ReleaseDir).Path
$out = Join-Path $repoRoot $OutDir
New-Item -ItemType Directory -Force -Path $out | Out-Null

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("devcleaner_portable_" + $Version + "_" + [guid]::NewGuid().ToString("N"))
$appDir = Join-Path $stage "DevCleaner"
New-Item -ItemType Directory -Force -Path $appDir | Out-Null
Copy-Item -Recurse -Path (Join-Path $release "*") -Destination $appDir
if (Test-Path (Join-Path $repoRoot "README.md")) {
  Copy-Item (Join-Path $repoRoot "README.md") $appDir
}
if (Test-Path (Join-Path $repoRoot "LICENSE")) {
  Copy-Item (Join-Path $repoRoot "LICENSE") $appDir
}

$zipPath = Join-Path $out ("DevCleaner-" + $Version + "-windows-x64-portable.zip")
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path $appDir -DestinationPath $zipPath -CompressionLevel Optimal
Remove-Item -Recurse -Force $stage
Write-Host ("Portable zip: " + $zipPath)
