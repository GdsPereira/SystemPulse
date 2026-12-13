# Contributing to SystemPulse

Thank you for your interest in contributing to **SystemPulse**!

## Prerequisites (Windows 10/11 x64)

- **Node.js 22+** (`npm`)
- **Rust toolchain** matching [`rust-toolchain.toml`](rust-toolchain.toml) (installed automatically via `rustup`)
- **Visual Studio Build Tools** with the **Desktop development with C++** workload (MSVC `link.exe` + Windows SDK)
- **WebView2 Runtime** (pre-installed on Windows 11 and modern Windows 10)

## Getting Started

```powershell
git clone <repo-url>
cd SystemPulse
npm ci
```

Run the app in development mode:

```powershell
npx tauri dev
```

## Verification Checklist Before Opening a PR

All pull requests are checked by [`.github/workflows/ci.yml`](.github/workflows/ci.yml). Run these locally before pushing:

### Frontend

```powershell
npm run typecheck
npm run lint
npm test
npm run build
```

### Rust Workspace

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --workspace --locked
```

## Coding & Safety Guidelines

- **Follow `.editorconfig` and `rustfmt.toml`** — keep diffs focused and clean.
- **Safety first:** Any destructive or system-modifying action must be opt-in, require explicit user confirmation, create a backup/rollback path via `pulse-safety`, and record an entry in `change_history`.
- **No shell injection:** Always invoke external binaries (`pnputil`, `netsh`, `winget`, `powercfg`, etc.) via `pulse-common`'s `CommandRunner` with explicit argument slices and timeouts.
- **No anti-cheat interference:** Never inject code, hook processes, or alter protected game memory.
- **Conventional Commits:** Prefer concise prefixes such as `feat(cleaner): ...`, `fix(drivers): ...`, `docs: ...`, `chore(ci): ...`.

## Further Reading

- [Architecture Overview](docs/ARCHITECTURE.md)
- [CLI Reference](docs/CLI.md)
- [Release Runbook](docs/RELEASE.md)
- [Security Policy](SECURITY.md)
