$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
$config = Get-Content -LiteralPath (Join-Path $projectRoot 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
$version = $config.version
$releaseRoot = Join-Path $projectRoot "release\v$version"
$portableRoot = Join-Path $releaseRoot 'LumaTray'
$binary = Join-Path $projectRoot 'src-tauri\target\release\easyadjustbrightness.exe'
$installer = Join-Path $projectRoot "src-tauri\target\release\bundle\nsis\LumaTray_$($version)_x64-setup.exe"
foreach ($inputFile in @($binary, $installer)) {
    if (-not (Test-Path -LiteralPath $inputFile -PathType Leaf)) { throw "Missing build output: $inputFile. Run npm run desktop:build first." }
}
New-Item -ItemType Directory -Force -Path $portableRoot | Out-Null
Copy-Item -LiteralPath $binary -Destination (Join-Path $portableRoot 'LumaTray.exe') -Force
Copy-Item -LiteralPath (Join-Path $projectRoot 'THIRD_PARTY_NOTICES.md') -Destination $portableRoot -Force
@"
LumaTray $version - Windows x64
https://github.com/hominhduc-dev/lumatray

Run LumaTray.exe. Microsoft Edge WebView2 Runtime is required.
Enable DDC/CI in the external monitor's own menu.
Close the window to keep LumaTray running in the system tray.
Right-click its tray icon for presets and Exit.
Configure global shortcuts and Start with Windows inside the app.
Run LumaTray.exe --background to start silently.

Laptop brightness requires a compatible WMI driver. It has not yet been
validated on a physical laptop. No software dimming fallback is included.
See THIRD_PARTY_NOTICES.md for third-party attribution and licenses.
"@ | Set-Content -LiteralPath (Join-Path $portableRoot 'README.txt') -Encoding utf8
$setupFile = Join-Path $releaseRoot "LumaTray-$version-windows-x64-setup.exe"
$zipFile = Join-Path $releaseRoot "LumaTray-$version-windows-x64-portable.zip"
Copy-Item -LiteralPath $installer -Destination $setupFile -Force
Compress-Archive -LiteralPath @((Join-Path $portableRoot 'LumaTray.exe'), (Join-Path $portableRoot 'README.txt'), (Join-Path $portableRoot 'THIRD_PARTY_NOTICES.md')) -DestinationPath $zipFile -Force
$checksums = foreach ($artifactPath in @($setupFile, $zipFile)) {
    $checksum = (Get-FileHash -LiteralPath $artifactPath -Algorithm SHA256).Hash.ToLowerInvariant()
    "$checksum  $(Split-Path -Leaf $artifactPath)"
}
$checksumFile = Join-Path $releaseRoot 'SHA256SUMS.txt'
$checksums | Set-Content -LiteralPath $checksumFile -Encoding ascii
[pscustomobject]@{ Version = $version; Installer = $setupFile; Portable = $zipFile; Checksums = $checksumFile } | ConvertTo-Json
