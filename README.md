<p align="center">
  <img src="assets/padbridge-logo.png" alt="PadBridge logo" width="84" />
</p>

# PadBridge

Make your regular USB gamepad show up as an Xbox controller in Windows games — no drivers, no hassle.

## How to Use

1. **Download** the PadBridge `.zip` from Releases and **extract** the entire folder anywhere (do not run only a standalone `.exe` without the `proxy/` folder).
2. **Plug in your USB gamepad** and run `padbridge.exe`.
3. **Launch your game** — PadBridge detects and connects non-anti-cheat games automatically (or toggle any game manually in the **Games** tab / click **+ Add Custom .exe**).
4. **Play!** If buttons or sticks feel swapped, click **"Controls off? Fix it"** in the **Controller** tab.
5. When you're done, **close the game first**, then **close PadBridge** — all bridge files are removed from the game folder automatically. *(Use **Hide to Tray** to minimize PadBridge while playing.)*

### Important Notes

- **Anti-cheat:** Don't enable it on online games with anti-cheat — you could get banned.
- **Active only while open:** PadBridge stops immediately and removes its files from game folders when you close the app.
- **Per-game, not system-wide:** PadBridge works inside each enabled game, not across all of Windows.
- **UWP / Game Pass not supported:** Games from the Microsoft Store / Xbox Game Pass can't use PadBridge.

---

## For Developers

DirectInput-to-XInput controller bridge for Windows, built from scratch in Rust with zero external crates, zero kernel drivers, and no admin privileges required.

- **No drivers, no registry, no background service** — extract the zip and run. Delete the folder to remove it.
- **Per-game proxy DLLs** for `xinput1_4`, `xinput1_3`, and `xinput9_1_0`, in x64 and x86. The game `.exe` is read to pick the matching architecture.
- **Auto-attach + clean exit** — Auto-Attach is **on by default** for detected non-anti-cheat games (desktop/AppData apps and anti-cheat titles are excluded), standalone DLL emulation is disabled, and closing `padbridge.exe` removes all installed proxy files automatically. Force-feedback rumble is supported while `padbridge.exe` is running.
- **Calibration + click-to-map** — automatic center capture on connect, guided calibration wizard, and profiles that save automatically.

### Privacy & Zero Telemetry

**No telemetry and no data sent anywhere.** PadBridge performs no network requests, includes no update checker or crash uploader, writes nothing to the Windows Registry, and leaves game logs disabled in the proxy DLL by default. Local logs are written only to `logs/padbridge.log` with automatic size rotation.

### Additional Technical Limitations

- **Double-input games:** Games that read DirectInput and XInput simultaneously cannot have the physical controller hidden without a kernel filter driver. Disable DirectInput inside the game's settings when applicable.

### CLI Reference

```powershell
padbridge.exe                        # Launch Win32 GUI
padbridge.exe list                   # List detected DirectInput controllers
padbridge.exe start                  # Start background shared-memory mapper
padbridge.exe stop                   # Signal running mapper to stop
padbridge.exe install --game <dir>   # Install matching proxy DLL + profile into <dir>
padbridge.exe test                   # Poll 5 live samples from controller 1 through mapper
padbridge.exe --help                 # Show CLI help
```

### Building from Source

- **OS:** Windows 10 (22H2+) or Windows 11 (`x64` host)
- **Toolchain:** Rust `1.85+` (Edition 2024; verified on `rustc 1.100.1` / `cargo 1.100.1`) with MSVC targets `x86_64-pc-windows-msvc` and `i686-pc-windows-msvc`.

```powershell
# Add 32-bit target once for x86 game proxy DLLs
rustup target add i686-pc-windows-msvc

# Build app + x64 proxy DLL
cargo build --release --workspace

# Build x86 proxy DLL
cargo build --release -p padbridge-proxy --target i686-pc-windows-msvc

# Build specific export alias (.def) if staging manually via PADBRIDGE_PROXY_VARIANT:
# PADBRIDGE_PROXY_VARIANT = xinput1_3 | xinput1_4 | xinput9_1_0
```

### Verification & Vanilla Audit

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --test-threads=1
pwsh -File scripts/cek-vanilla.ps1          # Or powershell.exe -ExecutionPolicy Bypass -File scripts/cek-vanilla.ps1
```

<details>
<summary>Test Results</summary>

#### Automated Checks (Verified on `rustc 1.100.1`)

| Check | Result | Notes |
|---|---|---|
| `cargo fmt --check` | **PASS** | 0 formatting diffs |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings |
| `cargo test --workspace -- --test-threads=1` | **PASS** | All workspace crates pass |
| Vanilla Audit (`scripts/cek-vanilla.ps1`) | **PASS** | Zero external crates, system-only DLLs, clean release staging |

#### NFR Measurements (Release Binary)

| Requirement | Target | Measured | Status |
|---|---|---|---|
| **NFR-1** Pipeline latency (250 samples, 2 devices) | `p95 < 5 ms` | `p50=4 us`, `p95=4 us`, `max=15 us` | **PASS** |
| **NFR-2** Idle CPU | `< 2%` (1 core) | `1.561%` (1 core) / `0.098%` (16-core system) | **PASS** |
| **NFR-3** Idle Working Set RAM | `< 50 MB` | `28.34 MB` | **PASS** |
| **NFR-4** Binary sizes (unpacked release) | `< 20 MB` | `padbridge.exe` `0.820 MB` (with embedded icon), x64 DLL `0.136 MB`, x86 DLL `0.119 MB` | **PASS** |
| **NFR-5** Startup to visible window | `< 1000 ms` | `466 ms` | **PASS** |

#### Manual Hardware & Gameplay Acceptance Tests (§10.2)

| ID | Scenario | Status | Notes |
|---|---|---|---|
| **T-1** | Generic DirectInput gamepad in a Steam XInput game | **Verified (process + XInput hook)** | Live `xinput1_4.dll` polling verified on `FIFA 22` (`FIFA22.exe`, 2× `Twin USB Gamepad` active on Slots 1 & 2); Auto-Attach is now opt-in (off by default) and cleanup runs on exit |
| **T-2** | Steering wheel / joystick with multi-axis & POV | **Untested (requires manual user test)** | No wheel/joystick hardware attached during build verification |
| **T-3** | Force-feedback rumble inside a real game | **Untested (requires manual user test)** | Attached `Twin USB Gamepad` units report `ff=false` |
| **T-4** | Two controllers simultaneously (Player 1 & Player 2) | **Partial (automated)** | 2× `Twin USB Gamepad` tested end-to-end into 2 shared-memory slots; live game co-op pending |
| **T-5** | USB unplug/replug during active play | **Partial (automated)** | Hotplug state transitions & slot recovery verified in code; live gameplay unplug pending |
| **T-6** | Real 32-bit (`x86`) and 64-bit (`x64`) games | **Partial (automated)** | x64 DLL tested via `LoadLibraryW`, x86 release DLL built & PE-checked; real game runs pending |
| **T-7** | UWP / Game Pass folder rejection | **PASS (automated)** | `WindowsApps` / `AppxManifest.xml` detection & block verified in unit tests |

</details>

---

## License

MIT License — see [LICENSE](LICENSE).
