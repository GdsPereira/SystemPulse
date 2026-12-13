# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `0.1.x` | Yes       |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for security vulnerabilities.

Instead, report security issues privately using **GitHub Security Advisories** ("Report a vulnerability" in the repository's **Security** tab), including:

- Affected component or crate (e.g., `pulse-drivers`, `pulse-gameboost`, Tauri IPC)
- Reproduction steps or proof of concept
- Expected impact (privilege escalation, command injection, arbitrary file/registry write, etc.)

We aim to acknowledge reports within **72 hours** and provide a remediation timeline after triage.

## Security Guarantees & Architecture Controls

SystemPulse operates on sensitive Windows subsystems and enforces the following defense-in-depth controls:

- **Strict Tauri v2 CSP & Capabilities:** The WebView enforces a locked-down Content Security Policy (`default-src 'self'; script-src 'self'`) and explicit Tauri v2 capability permissions.
- **Least-Privilege Launch (`asInvoker`):** The application starts with standard user privileges and requests UAC elevation only when the user explicitly triggers an administrative operation.
- **Input & Network Validation:** DNS server addresses are strictly validated as IPv4/IPv6 literals before invoking `netsh`/adapter configuration; package IDs and external commands are passed via argument arrays without shell interpolation.
- **Signed Drivers & Authenticode Verification:** Driver updates are sourced from Windows Update Agent (WHQL-signed) and installer binaries are verified with `WinVerifyTrust` before execution.
- **Reversible Mutations & Rollback (`pulse-safety`):** Driver installations require a System Restore Point and prior driver export (`pnputil /export-driver`); registry cleanup exports `.reg` backups first; state changes are logged locally in `change_history` and `snapshot.json`.
- **Passive Anti-Cheat Compatibility:** GameBoost never injects DLLs, hooks game processes, or modifies protected memory; it only adjusts OS-level scheduling (`EcoQoS` / E-Core affinity), RAM trim, and network QoS for background processes.
- **Zero Invasive Telemetry:** SystemPulse runs 100% locally and never transmits diagnostics, hardware inventories, or usage analytics to external servers.
