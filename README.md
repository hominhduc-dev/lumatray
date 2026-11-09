<p align="center"><img src="src-tauri/icons/icon.png" width="76" alt="LumaTray sun icon"></p>

# LumaTray

**Your monitors. Your brightness. One tray icon.**

A compact Windows desktop app for per-monitor brightness, customizable global hotkeys, and a transparent brightness OSD. Built with **Rust + Tauri 2 + React**.

[Download the latest release](https://github.com/hominhduc-dev/lumatray/releases/latest) · [Hướng dẫn tiếng Việt](docs/README.vi.md) · [Changelog](CHANGELOG.md)

![Windows build](https://github.com/hominhduc-dev/lumatray/actions/workflows/windows.yml/badge.svg)

<p align="center"><img src="docs/images/main.png" width="362" alt="LumaTray compact interface with separate monitor brightness sliders and tray presets"></p>

## Features

- **Real hardware brightness:** DDC/CI for external monitors, WMI for compatible built-in laptop panels.
- **Resilient DDC/CI:** session capability cache, bounded retries and reconnect handling. A missed read does not erase a known working capability.
- **Recognizable displays:** friendly monitor names from Windows display configuration.
- **Your own global hotkeys:** increase, decrease or set brightness for one monitor, all supported monitors, or the monitor under the pointer.
- **Quick tray presets:** Night 25%, Work 60%, Maximum 100%.
- **Transparent white OSD:** animated sun rays and brightness bar, without stealing focus or intercepting clicks.
- **Compact interface:** 360 × 420, with display, shortcut and settings tabs. The current interface is in Vietnamese.
- **Quiet startup:** launch silently with Windows; close the main window to keep the app in the tray.

## Download and use

Get a Windows x64 build from [Releases](https://github.com/hominhduc-dev/lumatray/releases/latest):

| Download | Use |
| --- | --- |
| `LumaTray-…-setup.exe` | Recommended installer |
| `LumaTray-…-portable.zip` | Extract and run `LumaTray.exe`; requires Microsoft Edge WebView2 Runtime |
| `SHA256SUMS.txt` | Verify the downloaded files |

Enable **DDC/CI** in your external monitor's own menu. Open LumaTray, adjust a slider, and configure shortcuts in **Phím tắt**. Right-click the sun icon in the system tray to use presets or exit. Enable **Khởi động cùng Windows** in **Cài đặt** for silent launch at login.

## Build from source

Requires Windows 10/11 x64, **Node.js 24+**, Rust stable **1.90+**, Microsoft C++ Build Tools with the Windows SDK, and WebView2 Runtime.

```powershell
git clone https://github.com/hominhduc-dev/lumatray.git
cd lumatray
npm ci
npm run desktop
```

The launchers use Rust from PATH, or a project-local toolchain in `.tools/`. To install a local toolchain, run `./tools/setup-rust.ps1`.

```powershell
npm test                                        # Frontend shortcut tests
npm run rust:test                               # Rust unit tests; hardware tests are ignored
node tools/cargo.mjs clippy --all-targets -- -D warnings
npm run desktop:build                           # Production exe + NSIS installer
./tools/package-release.ps1                      # Portable ZIP, installer copy and SHA-256 checksums
```

Packaged files are written to `release/v<version>/`. Windows CI runs the tests and publishes build artifacts on pushes to `main` and pull requests.

For compatibility with earlier development builds, the internal Rust binary remains `easyadjustbrightness.exe`, the settings directory remains `%APPDATA%\dev.minhduc.easyadjustbrightness`, and the Windows startup entry retains its existing name. Distributed portable builds are named `LumaTray.exe`.

## How it works

The Tauri UI sends requests to a dedicated Rust worker. The worker owns all physical monitor handles and COM/WMI objects, merges queued brightness changes, and sends absolute hardware writes. Readback happens after input has been idle for 250 ms. Monitor metadata and WMI instances are matched explicitly to avoid addressing the wrong panel.

```text
src/                         React UI, shortcut capture, OSD
src-tauri/src/display.rs      Hardware controllers and handle ownership
src-tauri/src/worker.rs       Serialized operations and input coalescing
src-tauri/src/display_config.rs  Friendly names and internal/external detection
src-tauri/src/wmi.rs          Thread-bound COM and laptop brightness
src-tauri/src/ddc_cache.rs    Capability cache and bounded retry
tools/                       Development launchers and release packaging
```

## Validation and limitations

- DDC/CI read/rescan and write/restore were tested on **MSI MP275** and **MSI MP252**.
- The **WMI backend has not yet been validated on a physical laptop**. It requires a compatible Windows driver.
- No software-dimming fallback, Linux/macOS support, contrast control, or scheduling in this release.
- HDR modes, docks and KVMs can restrict hardware brightness control.
- Builds are unsigned.
- Tauri uses WebView2 processes. This app prioritizes a customizable interface; it is not a native-only, minimal-memory utility.

Hardware tests are opt-in. The write test briefly changes each external display by 1% and restores its original brightness:

```powershell
node tools/cargo.mjs test attached_monitor_read_and_rescan -- --ignored --nocapture
node tools/cargo.mjs test attached_ddc_write_and_restore -- --ignored --nocapture
```

## Acknowledgements

[Monitorian](https://github.com/emoacht/Monitorian) informed the DDC/CI approach. [Universal Monitor Brightness Control](https://github.com/PriyanshuGeTRekT/Universal-Monitor-Brightness-control) informed capability caching, display metadata lookup and WMI handling. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the included third-party MIT attribution and terms.
