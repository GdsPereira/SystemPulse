# Changelog

All notable changes to **SystemPulse** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Split GitHub Actions workflows into `ci.yml` (PR/push validation) and `release.yml` (Windows x64 NSIS + portable ZIP releases with optional Authenticode signing and `SHA256SUMS.txt`).
- Dependabot configuration for Cargo (`src-tauri`), npm (`/`), and GitHub Actions.
- Pinned Rust toolchain (`rust-toolchain.toml`), `.editorconfig`, and `rustfmt.toml`.
- Project governance and living documentation (`LICENSE`, `SECURITY.md`, `CONTRIBUTING.md`, `docs/ARCHITECTURE.md`, `docs/CLI.md`, `docs/RELEASE.md`).
- Shared `CommandRunner` with timeouts and UTF-8 PowerShell handling, plus RAII `SafeHKey`/`SafeHandle` wrappers in `pulse-common`.

### Changed
- Application manifest switched to `asInvoker` with on-demand elevation (`elevate_to_admin`).
- Daemon startup and IPC snapshot reads moved to non-blocking async initialization with `RwLock`-cached snapshots.

### Fixed
- Hardened DNS IP validation and enabled strict Tauri v2 CSP & capabilities.
- Fixed DNS DHCP/`netsh` handling, PID reuse guard, dGPU backoff, and atomic snapshot writes.
- Hardened Windows Update Agent (WUA) result checks, SemVer runtime detection, and `powercfg`/`SysMain` tweaks.

## [0.1.0] - 2026-12-06

### Added
- Initial unified Windows 10/11 optimization suite built with Rust, Tauri v2, and React 18.
- 8-crate Rust workspace: `systempulse`, `pulse-common`, `pulse-safety`, `pulse-gameboost`, `pulse-cleaner`, `pulse-drivers`, `pulse-tuner`, and `pulse-toolbox`.
- 1-Click Care dashboard with Health Score (0–100), Deep Clean & Safe Registry, Startup Manager & System Tuner, Driver & Runtime Updater, GamePulse Turbo Mode, Rescue Center, Windows Diagnostics, Windows Update, App Manager (`winget`), and Printer Diagnostics.
- Headless CLI modes: `--check`, `--report`, `--self-test`, `--scheduled-maintenance`, and `--minimized`.
