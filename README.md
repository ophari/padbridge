# PadBridge

Native-vanilla DirectInput-to-XInput controller bridge for Windows, built from scratch in Rust (Edition 2024) with **zero external crates**, **zero kernel drivers**, and **no admin privileges required**.

> **Release status (`v1.0-rc1`):** All automated unit/integration tests (`49/49`), performance NFR benchmarks, and vanilla dependency/DLL audits pass. Live manual gameplay tests (`T-1`–`T-6`) remain unverified because no reference Steam game, wheel/joystick, or force-feedback controller has been tested interactively yet (see [Test Results](#test-results)).

---

## Key Features

- **Zero external crates (`Cargo.lock` contains only workspace crates):** Only Rust `std` plus hand-written Win32, GDI, DirectInput8 COM, and XInput FFI bindings.
- **No driver / no registry / no service:** Portable extract-and-run folder (`padbridge.exe` + per-game proxy DLLs). Remove by deleting the folder and removing installed game DLLs.
- **DirectInput8 enumeration & polling:** Supports 128 buttons, 8 axes, 2 POV hats, selectable polling rate (`125 / 250 / 500 / 1000 Hz`, default `250 Hz`), per-axis calibration + center capture, and hotplug detection.
- **Interactive visual calibration & click-to-map:** Click **Guided Calibrate Stik** to light up each Xbox 360 control step-by-step on the controller diagram, or click any drawn button/trigger/stick/D-Pad directly on **Calibrate & Test** and press your physical control — changes auto-save and apply live immediately.
- **Zero-touch Auto-Attach & Steam game discovery:** Mapper starts automatically on launch, scans installed Steam games for 1-click enable/disable, and watches newly launched non-anti-cheat game processes (`CreateToolhelp32Snapshot`) to attach `xinput1_4.dll`, `xinput1_3.dll`, and `xinput9_1_0.dll` automatically before XInput initializes.
- **4-slot XInput proxy DLL (`x64` & `x86`):** Supports `xinput1_4.dll` (including ordinal `@108` `XInputGetCapabilitiesEx`), `xinput1_3.dll`, and `xinput9_1_0.dll`, shared-memory mapper transport + 4-slot standalone DirectInput fallback, force-feedback rumble (`XInputSetState`), and automatic system DLL forwarding.
- **PE architecture check & per-game manager:** Reads the game `.exe` PE header (`x64` vs `x86`), blocks architecture mismatches, tracks installed folders in `games.list`, and cleanly uninstalls only PadBridge-placed files.

---

## Privacy & Zero Telemetry

**No telemetry and no data sent anywhere.** PadBridge performs no network requests, includes no update checker or crash uploader, writes nothing to the Windows Registry, and leaves game logs disabled in the proxy DLL by default. Local logs are written only to `logs/padbridge.log` with automatic size rotation.

---

## Important Limitations & Anti-Cheat Notice

- **Per-game installation only:** Without a kernel driver (such as ViGEmBus), Windows does not see a system-wide virtual controller. You must install PadBridge's proxy DLL into each target game folder.
- **UWP / Microsoft Store / Xbox Game Pass unsupported:** Protected `WindowsApps` directories block unsigned/side-loaded proxy DLLs; PadBridge detects UWP folders and blocks installation with an explicit error.
- **Anti-cheat warning:** Competitive multiplayer titles with anti-cheat (e.g., EAC, BattlEye, Vanguard, VAC) may flag foreign DLLs inside a game directory. PadBridge displays an explicit warning before installing and **never claims to be ban-safe**. Do not use per-game DLL injection on anti-cheat-protected online games unless the developer explicitly allows XInput wrappers.
- **Double-input games:** Games that read DirectInput and XInput simultaneously cannot have the physical controller hidden without a kernel filter driver. Disable DirectInput inside the game's settings when applicable.

---

## Usage

### 1. GUI (`padbridge.exe`)

1. Extract the release zip into any user-writable folder (no administrator privileges required).
2. Plug in your DirectInput gamepad/joystick and launch `padbridge.exe` — the background mapper starts automatically!
3. **Calibrate & Test tab:** Click **Start Guided Calibrate** so each control (`A`, `B`, `X`, `Y`, bumpers, triggers, sticks, D-Pad) lights up on the Xbox controller diagram one by one as you press it, OR click any control directly on the controller drawing to rebind just that input.
4. **Games (Auto) tab:** Keep **Auto-Attach Active Game: ON** and simply launch your game — PadBridge detects the game process automatically and attaches the matching XInput proxy DLLs (`xinput1_4.dll`, `xinput1_3.dll`, `xinput9_1_0.dll`). You can also 1-click **Enable / Disable** auto-detected Steam games or pick a custom `.exe`.
5. **Advanced Map & Diag tabs:** Fine-tune deadzone, anti-deadzone, response curves, axis inversion, polling rate (`125`–`1000 Hz`), and verify live in-game proxy heartbeats (`Heartbeat OK (In-Game)`).
8. Closing or minimizing runs in the **Win32 system tray** (`Start/Stop`, `Open Window`, `Exit`).

### 2. CLI

```powershell
padbridge.exe                        # Launch Win32 GUI
padbridge.exe list                   # List detected DirectInput controllers
padbridge.exe start                  # Start background shared-memory mapper
padbridge.exe stop                   # Signal running mapper to stop
padbridge.exe install --game <dir>   # Install matching proxy DLL + profile into <dir>
padbridge.exe test                   # Poll 5 live samples from controller 1 through mapper
padbridge.exe --help                 # Show CLI help
```

---

## Building from Source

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
cargo test --workspace
pwsh -File scripts/cek-vanilla.ps1          # Or powershell.exe -ExecutionPolicy Bypass -File scripts/cek-vanilla.ps1
```

---

## Test Results

### Automated Checks (Verified on `rustc 1.100.1`)

| Check | Result | Notes |
|---|---|---|
| `cargo fmt --check` | **PASS** | 0 formatting diffs |
| `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings |
| `cargo test --workspace` | **PASS (49/49)** | `core`: 26, `ffi`: 8, `app`: 7, `xinput`: 5, `input`: 2, `proxy`: 1 |
| Vanilla Audit (`scripts/cek-vanilla.ps1`) | **PASS** | Zero external crates, system-only DLLs, clean release staging |

### NFR Measurements (Release Binary)

| Requirement | Target | Measured | Status |
|---|---|---|---|
| **NFR-1** Pipeline latency (250 samples, 2 devices) | `p95 < 5 ms` | `p50=4 us`, `p95=4 us`, `max=15 us` | **PASS** |
| **NFR-2** Idle CPU | `< 2%` (1 core) | `1.561%` (1 core) / `0.098%` (16-core system) | **PASS** |
| **NFR-3** Idle Working Set RAM | `< 50 MB` | `28.34 MB` | **PASS** |
| **NFR-4** Binary sizes (unpacked release) | `< 20 MB` | `padbridge.exe` `0.557 MB`, x64 DLL `0.243 MB`, x86 DLL `0.213 MB` | **PASS** |
| **NFR-5** Startup to visible window | `< 1000 ms` | `466 ms` | **PASS** |

### Manual Hardware & Gameplay Acceptance Tests (§10.2)

| ID | Scenario | Status | Notes |
|---|---|---|---|
| **T-1** | Generic DirectInput gamepad in a Steam XInput game | **Verified (process + XInput hook)** | Zero-touch Auto-Attach & live `xinput1_4.dll` polling verified on `FIFA 22` (`FIFA22.exe`, 2× `Twin USB Gamepad` active on Slots 1 & 2) |
| **T-2** | Steering wheel / joystick with multi-axis & POV | **Untested (requires manual user test)** | No wheel/joystick hardware attached during build verification |
| **T-3** | Force-feedback rumble inside a real game | **Untested (requires manual user test)** | Attached `Twin USB Gamepad` units report `ff=false` |
| **T-4** | Two controllers simultaneously (Player 1 & Player 2) | **Partial (automated)** | 2× `Twin USB Gamepad` tested end-to-end into 2 shared-memory slots; live game co-op pending |
| **T-5** | USB unplug/replug during active play | **Partial (automated)** | Hotplug state transitions & slot recovery verified in code; live gameplay unplug pending |
| **T-6** | Real 32-bit (`x86`) and 64-bit (`x64`) games | **Partial (automated)** | x64 DLL tested via `LoadLibraryW`, x86 release DLL built & PE-checked; real game runs pending |
| **T-7** | UWP / Game Pass folder rejection | **PASS (automated)** | `WindowsApps` / `AppxManifest.xml` detection & block verified in unit tests |

---

## License

MIT License — see [LICENSE](LICENSE).
