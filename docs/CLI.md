# SystemPulse CLI Reference

In addition to its desktop GUI, `SystemPulse.exe` supports headless and automation flags handled before Tauri window initialization (`src-tauri/src/main.rs` and `src-tauri/src/lib.rs`).

For console flags (`--check`, `--report`, `--self-test`), `SystemPulse.exe` attaches to the parent terminal via `AttachConsole(ATTACH_PARENT_PROCESS)` so JSON output is printed directly to stdout.

## Flags

### `--check`

Runs a read-only diagnostic check and prints a pretty-printed JSON report including an `assessment` field (`"ok"` or `"attention"`).

```powershell
.\SystemPulse.exe --check
```

**Attention criteria:**
- `pnp_problem_devices > 0`, **or**
- `cleaner_reclaimable_bytes >= 2 GiB` (`2,147,483,648` bytes).

**Exit codes:**
- `0` — Healthy (`"assessment": "ok"`).
- `1` — Attention recommended (`"assessment": "attention"`).
- `3` — Evaluation failed (internal error or malformed report).

### `--report`

Runs the same read-only diagnostic check as `--check` and prints the full pretty-printed JSON report (including `"assessment"`), but always exits `0` when the report is generated successfully.

```powershell
.\SystemPulse.exe --report
```

**Exit codes:**
- `0` — Report generated.
- `3` — Evaluation failed.

### `--self-test`

Runs an end-to-end diagnostic smoke test across CPU topology, GPU telemetry, process sampling, cleaner scan, PnP/runtime inventory, tuner overview, and network latency (`1.1.1.1`). Prints the JSON payload to stdout and writes `self_test_report.json` next to `SystemPulse.exe` (falling back to the app data directory if the executable folder is not writable).

```powershell
.\SystemPulse.exe --self-test
```

**Exit codes:**
- `0` — Smoke test succeeded.
- `1` — Smoke test failed.

### `--scheduled-maintenance`

Executes the optional scheduled cleanup of user temporary files older than 7 days (`pulse_cleaner::run_scheduled_user_temp_cleanup`), logs the result to the local `change_history`, prints the JSON cleanup summary to stdout, and exits `0`.

```powershell
.\SystemPulse.exe --scheduled-maintenance
```

### `--minimized`

Starts the desktop application directly in the system tray without showing the WebView2 main window. Used by the optional Windows autostart entry.

```powershell
.\SystemPulse.exe --minimized
```

## Diagnostic JSON Fields (`--check`, `--report`, `--self-test`)

| Field | Type | Description |
| --- | --- | --- |
| `status` | `string` | `"ok"` when the probe completes. |
| `suite` | `string` | `"SystemPulse"`. |
| `is_elevated` | `boolean` | Whether the current process has Administrator privileges. |
| `topology` | `object` | Detected CPU physical/logical core & P/E-core topology. |
| `gpu` | `object` | GPU telemetry snapshot. |
| `process_count` | `number` | Number of active processes sampled. |
| `cleaner_categories` | `number` | Number of scanned cleanup categories. |
| `cleaner_reclaimable_bytes` | `number` | Total reclaimable bytes detected in dry-run scan. |
| `pnp_devices_count` | `number` | Total PnP devices inventoried. |
| `pnp_problem_devices` | `number` | PnP devices reporting an error status. |
| `runtimes_count` | `number` | Detected gamer runtimes. |
| `startup_items_count` | `number` | Detected startup entries. |
| `tweaks_count` | `number` | Available system tweaks. |
| `ping_ms` | `number \| null` | Latency probe result to `1.1.1.1` in milliseconds. |
| `snapshot_path` | `string` | Local path to `snapshot.json`. |
| `assessment` | `string` | Present on `--check` and `--report`: `"ok"` or `"attention"`. |
