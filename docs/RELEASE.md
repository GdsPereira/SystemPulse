# SystemPulse Release Runbook

This document describes how to cut, sign, verify, and publish a Windows x64 release of **SystemPulse** using [`.github/workflows/release.yml`](../.github/workflows/release.yml).

## 1. Version Bump Checklist

Before tagging a release, update the version consistently across all three manifests and update the changelog:

1. `package.json` (`"version"`)
2. `src-tauri/Cargo.toml` (`[workspace.package].version`)
3. `src-tauri/tauri.conf.json` (`"version"`)
4. `CHANGELOG.md` — move entries from `[Unreleased]` into `[X.Y.Z] - YYYY-MM-DD`

Run local verification:

```powershell
npm ci
npm run typecheck
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --workspace --locked
```

Commit the version bump:

```powershell
git commit -m "chore(release): bump version to vX.Y.Z"
```

## 2. Code Signing Configuration (Optional)

The release workflow supports Authenticode signing of both the standalone `SystemPulse.exe` and the NSIS installer:

- **PFX Secret (built-in):** Configure the following repository secrets in GitHub:
  - `SIGN_CERT_BASE64`: Base64-encoded `.pfx` code-signing certificate.
  - `SIGN_CERT_PASSWORD`: Password for the `.pfx` certificate.
- **SignPath / Azure Trusted Signing:** If using an external signing service, replace the `Optional Authenticode signing` step in `.github/workflows/release.yml` with the provider's official GitHub Action.
- If `SIGN_CERT_BASE64` is not set, the workflow skips signing cleanly and still produces unsigned build artifacts + checksums.

## 3. Triggering a Release

### Tagged GitHub Release

```powershell
git tag -a vX.Y.Z -m "SystemPulse vX.Y.Z"
git push origin main --follow-tags
```

Pushing a `v*` tag triggers `.github/workflows/release.yml`, which:

1. Runs frontend verification (`typecheck`, `lint`, `test`, `build`) and Rust workspace tests (`--locked`).
2. Builds the Windows x64 release binary and NSIS installer (`npx tauri build --bundles nsis --config '{"bundle":{"active":true}}'`).
3. Signs `*.exe` artifacts if `SIGN_CERT_BASE64` is configured.
4. Runs `SystemPulse.exe --self-test` and verifies `self_test_report.json`.
5. Packages `SystemPulse-<tag>-windows-x64-portable.zip` (containing `SystemPulse.exe`, `LICENSE`, `README.md`).
6. Generates `SHA256SUMS.txt` for all `.exe` and `.zip` artifacts.
7. Uploads workflow artifacts and publishes the GitHub Release via `softprops/action-gh-release@v2`.

### Manual Dry-Run (`workflow_dispatch`)

You can trigger `Release (Windows x64)` manually from the GitHub Actions tab with an optional version label (e.g., `v0.2.0-rc1`). Manual dispatches run the full build, signing, smoke test, packaging, and artifact upload without publishing a GitHub Release.

## 4. Verifying a Downloaded Release

```powershell
Get-FileHash .\SystemPulse.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```
