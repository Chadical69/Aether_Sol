param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = (Get-Location).Path
$release = Join-Path $root 'target/x86_64-pc-windows-msvc/release'
$portable = Join-Path $env:RUNNER_TEMP 'Aether-Portable'
New-Item -ItemType Directory -Force $portable, (Join-Path $portable 'codec'), "$root/dist" | Out-Null
Copy-Item -LiteralPath "$release/aether.exe" -Destination "$portable/Aether.exe"
Get-ChildItem -LiteralPath "$root/vendor/runtime" -File | Where-Object Name -ne '.gitkeep' | Copy-Item -Destination "$portable/codec"
Copy-Item -LiteralPath "$root/LICENSE" -Destination "$portable/Aether-LICENSE.txt"
$old = $env:AETHER_CODEC_DIR
$env:AETHER_CODEC_DIR = ''
try {
  $process = Start-Process -FilePath "$portable/Aether.exe" -ArgumentList '--smoke-test' -Wait -PassThru -NoNewWindow
  if ($process.ExitCode -ne 0) { throw "Portable smoke test failed ($($process.ExitCode))" }
} finally { $env:AETHER_CODEC_DIR = $old }
Compress-Archive -Path "$portable/*" -DestinationPath "$root/dist/Aether-$Version-Windows-x64-Portable.zip"
$setup = @(Get-ChildItem -LiteralPath "$release/bundle/nsis" -Filter '*.exe')
if ($setup.Count -ne 1 -or $setup[0].Length -lt 100000) { throw 'Expected one NSIS installer' }
$setupPath = "$root/dist/Aether-$Version-Windows-x64-Setup.exe"
Copy-Item -LiteralPath $setup[0].FullName -Destination $setupPath

# Exercise the installed layout, including the codec resources.
$installed = Join-Path $env:RUNNER_TEMP 'Aether-Installed'
$result = Start-Process -FilePath $setupPath -ArgumentList @('/S', "/D=$installed") -PassThru -Wait -NoNewWindow
if ($result.ExitCode -ne 0) { throw "Silent install failed ($($result.ExitCode))" }
$result = Start-Process -FilePath "$installed/aether.exe" -ArgumentList '--smoke-test' -PassThru -Wait -NoNewWindow
if ($result.ExitCode -ne 0) { throw "Installed smoke test failed ($($result.ExitCode))" }

