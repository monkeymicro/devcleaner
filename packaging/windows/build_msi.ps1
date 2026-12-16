param(
  [Parameter(Mandatory = $true)][string]$ReleaseDir,
  [string]$Version = "0.1.0",
  [string]$OutDir = "dist",
  [string]$WixDir = ""
)

# Builds a real Windows Installer package (.msi) with WiX Toolset v3.
# If WiX (heat.exe / candle.exe / light.exe) is not installed, this script
# downloads the official portable wix314-binaries.zip into <repo>/.tools/wix314.

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$release = (Resolve-Path $ReleaseDir).Path
$out = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $repoRoot $OutDir }
New-Item -ItemType Directory -Force -Path $out | Out-Null

function Find-WixBin([string]$explicit) {
  $candidates = @()
  if ($explicit) { $candidates += $explicit }
  $onPath = Get-Command "heat.exe" -ErrorAction SilentlyContinue
  if ($onPath) { $candidates += (Split-Path $onPath.Source -Parent) }
  if ($env:WIX) { $candidates += (Join-Path $env:WIX "bin") }
  $candidates += "C:\Program Files (x86)\WiX Toolset v3.14\bin"
  $candidates += "C:\Program Files\WiX Toolset v3.14\bin"
  $candidates += (Join-Path $repoRoot ".tools\wix314")
  foreach ($dir in $candidates) {
    if ($dir -and (Test-Path (Join-Path $dir "heat.exe")) -and (Test-Path (Join-Path $dir "candle.exe")) -and (Test-Path (Join-Path $dir "light.exe"))) {
      return $dir
    }
  }
  return $null
}

$wixBin = Find-WixBin $WixDir
if (-not $wixBin) {
  $toolsDir = Join-Path $repoRoot ".tools\wix314"
  $zipPath = Join-Path ([System.IO.Path]::GetTempPath()) "wix314-binaries.zip"
  Write-Host "WiX Toolset v3 not found - downloading portable binaries to $toolsDir ..."
  if (-not (Test-Path $zipPath) -or (Get-Item $zipPath).Length -lt 1000000) {
    $ProgressPreference = "SilentlyContinue"
    Invoke-WebRequest -Uri "https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip" -OutFile $zipPath -TimeoutSec 180
  }
  if (Test-Path $toolsDir) { Remove-Item -Recurse -Force $toolsDir }
  New-Item -ItemType Directory -Force -Path $toolsDir | Out-Null
  Expand-Archive -Path $zipPath -DestinationPath $toolsDir -Force
  $wixBin = Find-WixBin $toolsDir
  if (-not $wixBin) { throw "WiX binaries extracted but heat.exe/candle.exe/light.exe not found" }
}
Write-Host "Using WiX bin: $wixBin"

$heat = Join-Path $wixBin "heat.exe"
$candle = Join-Path $wixBin "candle.exe"
$light = Join-Path $wixBin "light.exe"

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("devcleaner_msi_" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $work | Out-Null

& $heat dir $release -cg AppFiles -dr INSTALLFOLDER -var var.ReleaseDir -gg -sreg -scom -sfrag -srd -arch x64 -out (Join-Path $work "harvest.wxs")
if ($LASTEXITCODE -ne 0) { throw "heat.exe failed ($LASTEXITCODE)" }

$wxs = Join-Path $repoRoot "packaging\windows\devcleaner.wxs"
$productObj = Join-Path $work "product.wixobj"
$harvestObj = Join-Path $work "harvest.wixobj"

& $candle -nologo -arch x64 "-dAppVersion=$Version" "-dReleaseDir=$release" -out $productObj $wxs
if ($LASTEXITCODE -ne 0) { throw "candle.exe (product) failed ($LASTEXITCODE)" }
& $candle -nologo -arch x64 "-dAppVersion=$Version" "-dReleaseDir=$release" -out $harvestObj (Join-Path $work "harvest.wxs")
if ($LASTEXITCODE -ne 0) { throw "candle.exe (harvest) failed ($LASTEXITCODE)" }

$msiPath = Join-Path $out ("DevCleaner-" + $Version + "-windows-x64.msi")
if (Test-Path $msiPath) { Remove-Item -Force $msiPath }
# ICE91 warnings are expected: this is an intentional per-user install
# (LocalAppData\Programs). light.exe returns 204 when only warnings occurred.
& $light -nologo -spdb -out $msiPath $productObj $harvestObj
if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 204) { throw "light.exe failed ($LASTEXITCODE)" }
if (-not (Test-Path $msiPath)) { throw "light.exe did not produce $msiPath" }

Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Write-Host ("MSI installer: " + $msiPath)
