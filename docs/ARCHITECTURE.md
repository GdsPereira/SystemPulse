# SystemPulse Architecture

SystemPulse is a Windows 10/11 desktop optimization, diagnostics, driver management, and real-time game-boost suite built on **Tauri v2**, a modular **8-crate Rust workspace**, and a **React 18 + TypeScript + Vite** frontend.

## High-Level Topology

```
┌──────────────────────────────────────────────────────────┐
│                 Frontend (src/, WebView2)                │
│  React 18 · TypeScript · Vite · Strict Tauri v2 CSP      │
└──────────────────────────┬───────────────────────────────┘
                           │ Tauri IPC (invoke)
┌──────────────────────────▼───────────────────────────────┐
│              Host Crate (src-tauri/src/)                 │
│  main.rs (CLI dispatch) · lib.rs (Tray + Async Daemon)   │
│  commands.rs (IPC handlers) · care_orchestrator.rs       │
└──────┬──────┬──────┬──────┬──────┬──────┬──────┬─────────┘
       │      │      │      │      │      │      │
       ▼      ▼      ▼      ▼      ▼      ▼      ▼
  pulse-  pulse-  pulse-  pulse-  pulse-  pulse-  pulse-
  common  safety gameboost cleaner drivers tuner toolbox
```

## 8-Crate Rust Workspace (`src-tauri/Cargo.toml`)

| Crate | Path | Responsibility |
| --- | --- | --- |
| `systempulse` | `src-tauri/` | Tauri v2 host binary/library: CLI entrypoints (`main.rs`), tray lifecycle, background daemon loop, cached dashboard snapshots (`Arc<RwLock<CachedDashboard>>`), IPC commands (`commands.rs`), and 1-Click Care orchestration (`care_orchestrator.rs`). |
| `pulse-common` | `src-tauri/crates/pulse-common` | Shared Win32 primitives: elevation detection (`is_elevated`), `CommandRunner` with explicit timeouts and UTF-8 PowerShell handling, and RAII wrappers (`SafeHKey`, `SafeHandle`). |
| `pulse-safety` | `src-tauri/crates/pulse-safety` | Safety & rollback layer: `SnapshotManager` (`snapshot.json` atomic writes), local `change_history`, System Restore Point creation, `.reg` registry backups, and driver export (`pnputil /export-driver`). |
| `pulse-gameboost` | `src-tauri/crates/pulse-gameboost` | Real-time GamePulse engine: hybrid CPU topology detection (P-Cores/E-Cores), foreground game watcher, background process impact analyzer, passive governor (`EcoQoS`, affinity, RAM trim), GPU/VRAM telemetry, DNS/QoS network tuning, and process whitelists. |
| `pulse-cleaner` | `src-tauri/crates/pulse-cleaner` | Non-destructive dry-run scanner and cleaner for temp files, shader caches, browser caches (preserving sessions/passwords), Recycle Bin, scheduled user temp maintenance, and conservative orphaned registry cleanup. |
| `pulse-drivers` | `src-tauri/crates/pulse-drivers` | Native PnP device inventory (`SetupAPI`/`CfgMgr32`), Windows Update Agent (`IUpdateSearcher`) WHQL driver lookup, GPU vendor detection, gamer runtime inventory/SemVer checks, and verified driver installation. |
| `pulse-tuner` | `src-tauri/crates/pulse-tuner` | Startup entry management (`HKCU`/`HKLM Run`, `StartupApproved`, Startup folder) and reversible Windows system/power/network/HAGS/WSL tweaks. |
| `pulse-toolbox` | `src-tauri/crates/pulse-toolbox` | Guided repair & diagnostics: `SFC`/`DISM`/network reset (`repair.rs`), large-file disk analyzer (`disk_analyzer.rs`), Defender/Firewall checks (`security.rs`), `winget` app manager (`software.rs`), Windows health & minidumps (`system_health.rs`), Windows Update (`windows_update.rs`), and print queue diagnostics (`printing.rs`). |

## Runtime Execution Model

- **Least-Privilege Startup (`asInvoker`):** SystemPulse launches without requiring UAC. Commands that mutate protected system state check elevation and prompt on demand via `elevate_to_admin`.
- **Non-Blocking Daemon & IPC:** `lib.rs` spawns an asynchronous background loop (`initialize_daemon_async` followed by periodic `run_background_tick` intervals: 2.5s in Gaming mode, 4.5s idle). Blocking Win32/WMI/GPU probes run inside `tokio::task::spawn_blocking`, and the UI reads from an `Arc<RwLock<CachedDashboard>>` so IPC calls never stall on the daemon mutex.
- **Low-Memory Tray Mode:** Closing the main window unloads the WebView2 instance while keeping the lightweight Rust tray daemon active. Re-opening from the tray recreates the WebView window on demand.
- **Release Profile:** Compiled with LTO, single codegen unit, symbol stripping, and `panic = "abort"` for a compact standalone Windows x64 binary.
