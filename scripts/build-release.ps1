param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path,
    [switch]$SkipVanillaGate
)

$ErrorActionPreference = "Stop"
Push-Location $RepoRoot
try {
    # Read workspace version from root Cargo.toml
    $cargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw "Could not parse workspace version from Cargo.toml"
    }
    $version = $Matches[1]
    $distName = "padbridge-v$version"
    $distRoot = Join-Path $RepoRoot "dist"
    $stageDir = Join-Path $distRoot $distName
    $zipPath = Join-Path $distRoot "$distName.zip"
    $sumsPath = Join-Path $distRoot "SHA256SUMS.txt"

    Write-Host "=== Building PadBridge v$version release artifacts ==="

    cargo build --release -p padbridge-app
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force }
    New-Item -ItemType Directory -Force -Path `
        (Join-Path $stageDir "proxy\x64"), `
        (Join-Path $stageDir "proxy\x86"), `
        (Join-Path $stageDir "profiles") | Out-Null

    Copy-Item (Join-Path $RepoRoot "target\release\padbridge.exe") (Join-Path $stageDir "padbridge.exe")
    Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $stageDir "README.md")
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $stageDir "LICENSE")
    Copy-Item (Join-Path $RepoRoot "profiles\gamepad-generik.padbridge") (Join-Path $stageDir "profiles\gamepad-generik.padbridge")

    foreach ($variant in @("xinput1_3", "xinput1_4", "xinput9_1_0")) {
        $env:PADBRIDGE_PROXY_VARIANT = $variant

        cargo build --release -p padbridge-proxy
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Copy-Item (Join-Path $RepoRoot "target\release\padbridge_proxy.dll") (Join-Path $stageDir "proxy\x64\$variant.dll")

        cargo build --release -p padbridge-proxy --target i686-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        Copy-Item (Join-Path $RepoRoot "target\i686-pc-windows-msvc\release\padbridge_proxy.dll") (Join-Path $stageDir "proxy\x86\$variant.dll")
    }
    Remove-Item Env:\PADBRIDGE_PROXY_VARIANT -ErrorAction SilentlyContinue

    # Verify PE Subsystem == WINDOWS_GUI (2) and embedded manifest
    $exePath = Join-Path $stageDir "padbridge.exe"
    $bytes = [System.IO.File]::ReadAllBytes($exePath)
    $peOff = [BitConverter]::ToInt32($bytes, 0x3C)
    $subsystem = [BitConverter]::ToUInt16($bytes, $peOff + 24 + 68)
    if ($subsystem -ne 2) {
        throw "Expected WINDOWS_GUI subsystem (2), got $subsystem"
    }
    $ascii = [System.Text.Encoding]::ASCII.GetString($bytes)
    if (-not ($ascii.Contains("gdiScaling") -and $ascii.Contains("PadBridge.App"))) {
        throw "Embedded High-DPI manifest missing from $exePath"
    }
    Write-Host "[PASS] PE Subsystem = WINDOWS_GUI (2) and embedded gdiScaling manifest verified." -ForegroundColor Green

    if (-not $SkipVanillaGate) {
        & (Join-Path $PSScriptRoot "cek-vanilla.ps1") -RepoRoot $RepoRoot -ReleaseDir $stageDir
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
    Compress-Archive -Path $stageDir -DestinationPath $zipPath -CompressionLevel Optimal

    $zipHash = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
    $exeHash = (Get-FileHash -Algorithm SHA256 -Path $exePath).Hash.ToLowerInvariant()
    @(
        "$zipHash  $distName.zip"
        "$exeHash  padbridge.exe"
    ) | Set-Content -Path $sumsPath -Encoding ASCII

    Write-Host "Release ready:" -ForegroundColor Green
    Write-Host ("  {0} ({1} bytes)" -f $zipPath, (Get-Item $zipPath).Length)
    Write-Host ("  {0} ({1} bytes)" -f $exePath, (Get-Item $exePath).Length)
    Write-Host ("  {0}" -f $sumsPath)
} finally {
    Pop-Location
}
