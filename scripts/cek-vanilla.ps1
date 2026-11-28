param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path,
    [string]$ReleaseDir = ""
)

$ErrorActionPreference = "Stop"
$failed = $false

function Fail-Check([string]$Message) {
    Write-Host "[FAIL] $Message" -ForegroundColor Red
    $script:failed = $true
}

function Pass-Check([string]$Message) {
    Write-Host "[PASS] $Message" -ForegroundColor Green
}

Write-Host "=== PadBridge Vanilla Gate Check (PRD 10.3) ==="

# ---------------------------------------------------------------------------
# Gate 1: Zero external crates in Cargo.toml & Cargo.lock
# ---------------------------------------------------------------------------
$allowedCrates = @(
    "padbridge-core",
    "padbridge-ffi",
    "padbridge-input",
    "padbridge-xinput",
    "padbridge-proxy",
    "padbridge-app"
)

$cargoTomls = @((Join-Path $RepoRoot "Cargo.toml")) + (Get-ChildItem (Join-Path $RepoRoot "crates") -Filter "Cargo.toml" -Recurse | ForEach-Object { $_.FullName })
foreach ($tomlPath in $cargoTomls) {
    $lines = Get-Content $tomlPath
    $inDeps = $false
    foreach ($rawLine in $lines) {
        $line = ($rawLine -split "#", 2)[0].Trim()
        if ([string]::IsNullOrWhiteSpace($line)) { continue }
        if ($line -match '^\[(.+)\]$') {
            $sec = $Matches[1].Trim()
            $inDeps = ($sec -eq "dependencies" -or $sec -eq "dev-dependencies" -or $sec -eq "build-dependencies" -or $sec -eq "workspace.dependencies" -or $sec -match '\.dependencies$')
            continue
        }
        if ($inDeps -and $line -match '^([A-Za-z0-9_-]+)\s*=') {
            $depName = $Matches[1]
            if ($allowedCrates -notcontains $depName) {
                Fail-Check "External dependency '$depName' found in $tomlPath"
            }
        }
    }
}

$lockPath = Join-Path $RepoRoot "Cargo.lock"
if (-not (Test-Path $lockPath)) {
    Fail-Check "Cargo.lock is missing at $lockPath"
} else {
    $lockLines = Get-Content $lockPath
    $expectName = $false
    foreach ($rawLine in $lockLines) {
        $line = $rawLine.Trim()
        if ($line -eq "[[package]]") {
            $expectName = $true
            continue
        }
        if ($expectName -and $line -match '^name\s*=\s*"([^"]+)"$') {
            $pkg = $Matches[1]
            $expectName = $false
            if ($allowedCrates -notcontains $pkg) {
                Fail-Check "External crate '$pkg' found in Cargo.lock"
            }
        }
    }
}

if (-not $failed) {
    Pass-Check "Gate 1: Zero external dependencies across all Cargo.toml files and Cargo.lock."
}

# ---------------------------------------------------------------------------
# Gate 2: Loaded DLLs of padbridge.exe and static PE imports of exe + proxy DLLs
# ---------------------------------------------------------------------------
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class VanillaPeProbe {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    public static IntPtr FindPadBridgeWindow(uint targetPid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, _) => {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid == targetPid && IsWindowVisible(h)) {
                var cls = new StringBuilder(128);
                GetClassName(h, cls, cls.Capacity);
                if (cls.ToString() == "PadBridgePrototypeWindowClass") {
                    found = h;
                    return false;
                }
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    private static uint RvaToOffset(uint rva, uint[,] sections, int count) {
        for (int i = 0; i < count; i++) {
            uint va = sections[i, 0];
            uint vs = sections[i, 1];
            uint rawSize = sections[i, 2];
            uint rawPtr = sections[i, 3];
            uint span = Math.Max(vs, rawSize);
            if (rva >= va && rva < va + span) {
                return rawPtr + (rva - va);
            }
        }
        return 0;
    }

    public static string[] ReadImportedDlls(string path) {
        byte[] data = File.ReadAllBytes(path);
        if (data.Length < 0x40 || data[0] != (byte)'M' || data[1] != (byte)'Z') {
            throw new InvalidDataException("Not a valid MZ/PE file: " + path);
        }
        int peOffset = BitConverter.ToInt32(data, 0x3C);
        if (peOffset <= 0 || peOffset + 24 >= data.Length ||
            data[peOffset] != (byte)'P' || data[peOffset + 1] != (byte)'E' ||
            data[peOffset + 2] != 0 || data[peOffset + 3] != 0) {
            throw new InvalidDataException("Missing PE signature: " + path);
        }

        ushort sectionsCount = BitConverter.ToUInt16(data, peOffset + 6);
        ushort optSize = BitConverter.ToUInt16(data, peOffset + 20);
        int optOffset = peOffset + 24;
        ushort magic = BitConverter.ToUInt16(data, optOffset);

        int ddOffset;
        if (magic == 0x10B) {
            ddOffset = optOffset + 96; // PE32
        } else if (magic == 0x20B) {
            ddOffset = optOffset + 112; // PE32+
        } else {
            throw new InvalidDataException("Unknown PE optional header magic: " + magic);
        }

        // DataDirectory[1] is Import Table
        uint importRva = BitConverter.ToUInt32(data, ddOffset + 8);
        if (importRva == 0) {
            return Array.Empty<string>();
        }

        int secTable = optOffset + optSize;
        uint[,] sections = new uint[sectionsCount, 4];
        for (int i = 0; i < sectionsCount; i++) {
            int s = secTable + i * 40;
            sections[i, 1] = BitConverter.ToUInt32(data, s + 8);  // VirtualSize
            sections[i, 0] = BitConverter.ToUInt32(data, s + 12); // VirtualAddress
            sections[i, 2] = BitConverter.ToUInt32(data, s + 16); // SizeOfRawData
            sections[i, 3] = BitConverter.ToUInt32(data, s + 20); // PointerToRawData
        }

        uint importOff = RvaToOffset(importRva, sections, sectionsCount);
        if (importOff == 0) {
            return Array.Empty<string>();
        }

        var result = new List<string>();
        uint cur = importOff;
        while (cur + 20 <= data.Length) {
            uint origFirstThunk = BitConverter.ToUInt32(data, (int)cur);
            uint nameRva = BitConverter.ToUInt32(data, (int)cur + 12);
            uint firstThunk = BitConverter.ToUInt32(data, (int)cur + 16);
            if (origFirstThunk == 0 && nameRva == 0 && firstThunk == 0) {
                break;
            }
            uint nameOff = RvaToOffset(nameRva, sections, sectionsCount);
            if (nameOff > 0 && nameOff < data.Length) {
                int end = (int)nameOff;
                while (end < data.Length && data[end] != 0) end++;
                string dll = Encoding.ASCII.GetString(data, (int)nameOff, end - (int)nameOff);
                result.Add(dll);
            }
            cur += 20;
        }
        return result.ToArray();
    }
}
"@

$targetDir = if (-not [string]::IsNullOrWhiteSpace($ReleaseDir)) {
    (Resolve-Path $ReleaseDir).Path
} else {
    $null
}

$exeToTest = if ($targetDir) {
    Join-Path $targetDir "padbridge.exe"
} else {
    Join-Path $RepoRoot "target\release\padbridge.exe"
}

$dllsToInspect = @()
if ($targetDir) {
    $dllsToInspect = Get-ChildItem $targetDir -Filter "*.dll" -Recurse | ForEach-Object { $_.FullName }
} else {
    foreach ($candidate in @(
        (Join-Path $RepoRoot "target\release\padbridge_proxy.dll"),
        (Join-Path $RepoRoot "target\i686-pc-windows-msvc\release\padbridge_proxy.dll")
    )) {
        if (Test-Path $candidate) { $dllsToInspect += $candidate }
    }
}

$allowedSystemImports = @(
    "kernel32.dll",
    "ntdll.dll",
    "ole32.dll",
    "user32.dll",
    "gdi32.dll",
    "shell32.dll",
    "comdlg32.dll",
    "advapi32.dll",
    "dinput8.dll",
    "bcryptprimitives.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "ucrtbase.dll"
)

function Test-IsAllowedImport([string]$DllName) {
    $lower = $DllName.ToLowerInvariant()
    if ($lower -like "api-ms-win-crt-*.dll" -or $lower -like "api-ms-win-core-*.dll" -or $lower -like "api-ms-win-security-*.dll") {
        return $true
    }
    if ($allowedSystemImports -contains $lower) {
        $sysPath = Join-Path (Join-Path $env:SystemRoot "System32") $lower
        return (Test-Path $sysPath)
    }
    return $false
}

if (-not (Test-Path $exeToTest)) {
    Fail-Check "Release executable not found: $exeToTest"
} else {
    $exeImports = [VanillaPeProbe]::ReadImportedDlls($exeToTest)
    foreach ($imp in $exeImports) {
        if (-not (Test-IsAllowedImport $imp)) {
            Fail-Check "Unexpected PE import '$imp' in $exeToTest"
        }
    }

    foreach ($dllPath in $dllsToInspect) {
        $dllImports = [VanillaPeProbe]::ReadImportedDlls($dllPath)
        foreach ($imp in $dllImports) {
            if (-not (Test-IsAllowedImport $imp)) {
                Fail-Check "Unexpected PE import '$imp' in $dllPath"
            }
        }
    }

    # Runtime loaded module verification on live padbridge.exe process (run in temp dir to keep staging clean)
    $probeDir = Join-Path $env:TEMP ("padbridge-vanilla-probe-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $probeDir -Force | Out-Null
    $probeExe = Join-Path $probeDir "padbridge.exe"
    Copy-Item $exeToTest $probeExe

    $appDir = $probeDir.ToLowerInvariant()
    $winRoot = $env:SystemRoot.ToLowerInvariant()
    $sysPrefixes = @(
        (Join-Path $winRoot "system32\"),
        (Join-Path $winRoot "syswow64\"),
        (Join-Path $winRoot "winsxs\")
    )

    $proc = Start-Process -FilePath $probeExe -WorkingDirectory $probeDir -PassThru
    try {
        $hwnd = [IntPtr]::Zero
        $deadline = (Get-Date).AddSeconds(5)
        while ((Get-Date) -lt $deadline) {
            $hwnd = [VanillaPeProbe]::FindPadBridgeWindow([uint32]$proc.Id)
            if ($hwnd -ne [IntPtr]::Zero) { break }
            Start-Sleep -Milliseconds 25
        }
        Start-Sleep -Milliseconds 300
        $proc.Refresh()
        $modules = @($proc.Modules)
        if ($modules.Count -eq 0) {
            Fail-Check "Unable to enumerate loaded modules for padbridge.exe"
        }
        foreach ($mod in $modules) {
            $modPath = $mod.FileName.ToLowerInvariant()
            if ($modPath -eq $probeExe.ToLowerInvariant()) { continue }
            $inApp = $modPath.StartsWith($appDir + "\")
            $inSys = $false
            foreach ($p in $sysPrefixes) {
                if ($modPath.StartsWith($p)) { $inSys = $true; break }
            }
            if (-not ($inApp -or $inSys)) {
                Fail-Check "Non-system/non-app module loaded at runtime: $($mod.FileName)"
            }
        }
        if ($hwnd -ne [IntPtr]::Zero) {
            [void][VanillaPeProbe]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        if (-not $proc.WaitForExit(3000)) {
            $proc.Kill()
        }
    } catch {
        if (-not $proc.HasExited) { $proc.Kill() }
        Fail-Check "Runtime module inspection error: $_"
    } finally {
        if (Test-Path $probeDir) { Remove-Item $probeDir -Recurse -Force }
    }

    if (-not $failed) {
        Pass-Check "Gate 2: Static PE imports and live runtime loaded modules contain only Windows system DLLs and project binaries."
    }
}

# ---------------------------------------------------------------------------
# Gate 3: Clean release folder contents (when -ReleaseDir is specified)
# ---------------------------------------------------------------------------
if ($targetDir) {
    $expectedRelPaths = @(
        "padbridge.exe",
        "README.md",
        "LICENSE",
        "profiles\gamepad-generik.padbridge",
        "proxy\x64\xinput1_3.dll",
        "proxy\x64\xinput1_4.dll",
        "proxy\x64\xinput9_1_0.dll",
        "proxy\x86\xinput1_3.dll",
        "proxy\x86\xinput1_4.dll",
        "proxy\x86\xinput9_1_0.dll"
    )

    $actualRelPaths = Get-ChildItem $targetDir -File -Recurse | ForEach-Object {
        $_.FullName.Substring($targetDir.Length).TrimStart("\")
    } | Sort-Object

    foreach ($rel in $actualRelPaths) {
        if ($expectedRelPaths -notcontains $rel) {
            Fail-Check "Unexpected file in release folder: $rel"
        }
    }
    foreach ($req in $expectedRelPaths) {
        if ($actualRelPaths -notcontains $req) {
            Fail-Check "Missing required release file: $req"
        }
    }

    if (-not $failed) {
        Pass-Check "Gate 3: Release folder contains strictly PadBridge artifacts (no third-party DLLs or extra files)."
    }
} else {
    Write-Host "[INFO] Gate 3 skipped (pass -ReleaseDir <path> to validate release staging directory)."
}

if ($failed) {
    exit 1
}
Write-Host "ALL VANILLA CHECKS PASSED." -ForegroundColor Green
exit 0
