param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'

function Test-AetherPackage([string]$Executable, [string]$Layout) {
  $previousCodecDir = $env:AETHER_CODEC_DIR
  Remove-Item -LiteralPath Env:AETHER_CODEC_DIR -ErrorAction SilentlyContinue
  try {
    $process = Start-Process -FilePath $Executable -ArgumentList '--smoke-test' -Wait -PassThru -NoNewWindow
    if ($process.ExitCode -ne 0) { throw "$Layout smoke test failed ($($process.ExitCode))" }
  } finally {
    if ($null -ne $previousCodecDir) { $env:AETHER_CODEC_DIR = $previousCodecDir }
  }
}

$root = (Get-Location).Path
$release = Join-Path $root 'target/x86_64-pc-windows-msvc/release'
$config = Get-Content -LiteralPath (Join-Path $root 'tauri.conf.json') -Raw | ConvertFrom-Json
$nsis = Join-Path $release 'bundle/nsis'
$installerName = '{0}_{1}_x64-setup.exe' -f $config.productName, $config.version
$installer = Join-Path $nsis $installerName
if (-not (Test-Path -LiteralPath $installer -PathType Leaf)) {
  $found = @(Get-ChildItem -LiteralPath $nsis -File -Filter '*.exe' -ErrorAction SilentlyContinue)
  $listing = if ($found.Count) { $found.Name -join ', ' } else { '(none)' }
  throw "NSIS installer $installerName is missing from $nsis. Executables found: $listing"
}
$installerInfo = Get-Item -LiteralPath $installer
if ($installerInfo.Length -lt 100000) {
  throw "NSIS installer $installerName is incomplete ($($installerInfo.Length) bytes)"
}

$portable = Join-Path $env:RUNNER_TEMP 'Aether-Portable'
New-Item -ItemType Directory -Force $portable, (Join-Path $portable 'codec'), "$root/dist" | Out-Null
Copy-Item -LiteralPath "$release/aether.exe" -Destination "$portable/Aether.exe"
Get-ChildItem -LiteralPath "$root/vendor/runtime" -File | Where-Object Name -ne '.gitkeep' | Copy-Item -Destination "$portable/codec"
Copy-Item -LiteralPath "$root/LICENSE" -Destination "$portable/Aether-LICENSE.txt"
Test-AetherPackage -Executable "$portable/Aether.exe" -Layout Portable
Compress-Archive -Path "$portable/*" -DestinationPath "$root/dist/Aether-$Version-Windows-x64-Portable.zip"
$setupPath = "$root/dist/Aether-$Version-Windows-x64-Setup.exe"
Copy-Item -LiteralPath $installer -Destination $setupPath

# Exercise the installed layout, including the codec resources.
$installed = Join-Path $env:RUNNER_TEMP 'Aether-Installed'
$result = Start-Process -FilePath $setupPath -ArgumentList @('/S', "/D=$installed") -PassThru -Wait -NoNewWindow
if ($result.ExitCode -ne 0) { throw "Silent install failed ($($result.ExitCode))" }
Test-AetherPackage -Executable "$installed/aether.exe" -Layout Installed

