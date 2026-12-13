pub mod care_orchestrator;
pub mod commands;

use pulse_cleaner::scan_cleaner;
use pulse_common::is_elevated;
use pulse_common::process::run_command_with_timeout;
use pulse_drivers::scan_local_drivers_and_runtimes;
use pulse_gameboost::models::{DashboardSnapshot, GameModeState, GpuTelemetry};
use pulse_gameboost::{
    build_dashboard_snapshot, enter_gaming_mode, exit_gaming_mode, game_watcher, gpu,
    initialize_daemon_async, network, perform_full_rollback, run_background_tick, topology,
    GameBoostDaemon,
};
use pulse_safety::snapshot::{AppConfig, SnapshotManager};
use pulse_toolbox::{printing, security, system_health};
use pulse_tuner::get_tuner_overview;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

pub static SHOULD_EXIT: AtomicBool = AtomicBool::new(false);
static LOG_GUARD: OnceLock<WorkerGuard> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

/// Initializes daily rotating structured file logging under `<app_dir>/logs/systempulse.log`.
/// Respects `RUST_LOG` and defaults to `info`. Safe to call multiple times.
pub fn init_logging(app_dir: &Path) {
    if LOG_GUARD.get().is_some() {
        return;
    }

    let logs_dir = app_dir.join("logs");
    if let Err(err) = std::fs::create_dir_all(&logs_dir) {
        eprintln!(
            "Failed to create logs directory {}: {err}",
            logs_dir.display()
        );
        return;
    }

    let file_appender = tracing_appender::rolling::daily(&logs_dir, "systempulse.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    if tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init()
        .is_ok()
    {
        if LOG_GUARD.set(guard).is_err() {
            tracing::debug!("Logging guard was already initialized by another thread");
        }
        tracing::info!(logs_dir = %logs_dir.display(), "Structured logging initialized");
    }
}

/// Installs a global panic hook that records the panic payload and source location
/// via `tracing::error!` and appends a fallback crash note to `<app_dir>/logs/crash.log`.
pub fn install_panic_hook(app_dir: PathBuf) {
    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            let payload = panic_info
                .payload()
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| {
                    panic_info
                        .payload()
                        .downcast_ref::<String>()
                        .map(String::as_str)
                })
                .unwrap_or("<non-string panic payload>");

            let location = panic_info
                .location()
                .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
                .unwrap_or_else(|| "<unknown location>".to_string());

            tracing::error!(
                location = %location,
                payload = %payload,
                "Unhandled application panic"
            );

            let logs_dir = app_dir.join("logs");
            if std::fs::create_dir_all(&logs_dir).is_ok() {
                let crash_log = logs_dir.join("crash.log");
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&crash_log)
                {
                    let timestamp = chrono::Utc::now().to_rfc3339();
                    let _ = writeln!(file, "[{timestamp}] PANIC at {location}: {payload}");
                }
            }

            default_hook(panic_info);
        }));
    });
}

pub struct CachedDashboard {
    pub snapshot: DashboardSnapshot,
    pub game_started_instant: Option<Instant>,
}

pub struct AppState {
    pub app_dir: PathBuf,
    pub daemon: Arc<Mutex<GameBoostDaemon>>,
    pub cached_snapshot: Arc<RwLock<CachedDashboard>>,
    pub repair_running: Arc<AtomicBool>,
    pub disk_scan_cancel: Arc<AtomicBool>,
    pub disk_scan_in_progress: Arc<AtomicBool>,
}

pub fn refresh_cached_snapshot(cached: &RwLock<CachedDashboard>, daemon: &GameBoostDaemon) {
    let snap = build_dashboard_snapshot(daemon);
    let started = daemon.game_started_instant;
    if let Ok(mut guard) = cached.write() {
        guard.snapshot = snap;
        guard.game_started_instant = started;
    }
}

pub fn read_cached_snapshot(cached: &RwLock<CachedDashboard>) -> Result<DashboardSnapshot, String> {
    let guard = cached
        .read()
        .map_err(|_| "Cache de snapshot bloqueado.".to_string())?;
    let mut snap = guard.snapshot.clone();
    if let (Some(ref mut g), Some(started)) = (&mut snap.active_game, guard.game_started_instant) {
        g.elapsed_secs = started.elapsed().as_secs();
    }
    Ok(snap)
}

pub fn open_or_focus_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if let Err(err) = win.show() {
            tracing::warn!("Failed to show main window: {err}");
        }
        if let Err(err) = win.unminimize() {
            tracing::warn!("Failed to unminimize main window: {err}");
        }
        if let Err(err) = win.set_focus() {
            tracing::warn!("Failed to focus main window: {err}");
        }
    } else if let Err(err) =
        WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("SystemPulse — Manutenção, Drivers & GamePulse")
            .inner_size(1220.0, 780.0)
            .min_inner_size(980.0, 640.0)
            .resizable(true)
            .build()
    {
        tracing::error!("Failed to build main window: {err}");
    }
}

fn is_path_boundary(byte: Option<u8>) -> bool {
    match byte {
        None => true,
        Some(b) => matches!(
            b,
            b'\\'
                | b'/'
                | b'"'
                | b'\''
                | b' '
                | b'\t'
                | b'\r'
                | b'\n'
                | b','
                | b';'
                | b')'
                | b']'
                | b'}'
        ),
    }
}

fn replace_case_insensitive_profile(input: &str, profile: &str) -> String {
    let trimmed = profile.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return input.to_string();
    }

    let needle_lower = trimmed.to_ascii_lowercase();
    let input_lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(rel_idx) = input_lower[cursor..].find(&needle_lower) {
        let start = cursor + rel_idx;
        let end = start + trimmed.len();
        let next_byte = input.as_bytes().get(end).copied();

        if is_path_boundary(next_byte) {
            out.push_str(&input[cursor..start]);
            if input[end..].starts_with("\\\\") {
                out.push_str("%USERPROFILE%\\\\");
                cursor = end + 2;
            } else if matches!(next_byte, Some(b'\\') | Some(b'/')) {
                out.push_str("%USERPROFILE%\\");
                cursor = end + 1;
            } else {
                out.push_str("%USERPROFILE%");
                cursor = end;
            }
        } else {
            out.push_str(&input[cursor..end]);
            cursor = end;
        }
    }

    out.push_str(&input[cursor..]);
    out
}

/// Replaces local Windows user profile paths (`%USERPROFILE%` and `<Drive>:\Users\<username>\`)
/// with `%USERPROFILE%\` so self-test reports never leak local username PII.
pub fn redact_user_paths(input: &str) -> String {
    let mut stage = input.to_string();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            stage = replace_case_insensitive_profile(&stage, trimmed);
            let escaped = trimmed.replace('\\', "\\\\");
            if escaped != trimmed {
                stage = replace_case_insensitive_profile(&stage, &escaped);
            }
            let forward = trimmed.replace('\\', "/");
            if forward != trimmed {
                stage = replace_case_insensitive_profile(&stage, &forward);
            }
        }
    }

    let bytes = stage.as_bytes();
    let lower = stage.to_ascii_lowercase();
    let mut out = String::with_capacity(stage.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() && i + 1 < bytes.len() && bytes[i + 1] == b':' {
            let rest_lower = &lower[i + 2..];
            let (prefix_len, is_double_escaped) = if rest_lower.starts_with("\\\\users\\\\") {
                (2 + 9, true)
            } else if rest_lower.starts_with("\\users\\") || rest_lower.starts_with("/users/") {
                (2 + 7, false)
            } else {
                (0, false)
            };

            if prefix_len > 0 {
                let user_start = i + prefix_len;
                let mut user_end = user_start;
                while user_end < bytes.len() && !is_path_boundary(Some(bytes[user_end])) {
                    user_end += 1;
                }

                if user_end > user_start {
                    if is_double_escaped && stage[user_end..].starts_with("\\\\") {
                        out.push_str("%USERPROFILE%\\\\");
                        i = user_end + 2;
                        continue;
                    } else if !is_double_escaped
                        && matches!(bytes.get(user_end), Some(b'\\') | Some(b'/'))
                    {
                        out.push_str("%USERPROFILE%\\");
                        i = user_end + 1;
                        continue;
                    } else {
                        out.push_str("%USERPROFILE%");
                        i = user_end;
                        continue;
                    }
                }
            }
        }

        if let Some(ch) = stage[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

pub fn redact_json_value(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(s) => {
            *s = redact_user_paths(s);
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_json_value(item);
            }
        }
        serde_json::Value::Object(map) => {
            for val in map.values_mut() {
                redact_json_value(val);
            }
        }
        _ => {}
    }
}

fn check_winget_availability() -> serde_json::Value {
    match run_command_with_timeout("winget", &["--version"], Duration::from_secs(5)) {
        Ok(out) if out.success && !out.timed_out => serde_json::json!({
            "winget_available": true,
            "winget_version": out.stdout.trim(),
            "error": serde_json::Value::Null,
        }),
        Ok(out) if out.timed_out => serde_json::json!({
            "winget_available": false,
            "winget_version": serde_json::Value::Null,
            "error": "winget --version timed out",
        }),
        Ok(out) => serde_json::json!({
            "winget_available": false,
            "winget_version": serde_json::Value::Null,
            "error": out.stderr.trim(),
        }),
        Err(err) => serde_json::json!({
            "winget_available": false,
            "winget_version": serde_json::Value::Null,
            "error": err,
        }),
    }
}

pub fn run_self_test() -> Result<String, String> {
    let topo = topology::detect_cpu_topology();
    let snapshot = SnapshotManager::new_at(SnapshotManager::default_app_dir());
    let mut analyzer = pulse_gameboost::analyzer::ImpactAnalyzer::new(topo.total_logical);
    std::thread::sleep(Duration::from_millis(300));
    let (gpu_tel, gpu_procs) = gpu::query_gpu_snapshot();
    let sample = analyzer.sample(
        None,
        game_watcher::get_foreground_pid(),
        std::process::id(),
        &AppConfig::default().user_whitelist,
        &[],
        &HashSet::new(),
        &HashSet::new(),
        &gpu_procs,
    );

    let cleaner = scan_cleaner();
    let drivers = scan_local_drivers_and_runtimes();
    let tuner = get_tuner_overview();

    // Read-only pulse-toolbox smoke checks
    let health = system_health::get_system_health();
    let printers = printing::list_printers();
    let protection = security::get_protection_overview();
    let software = check_winget_availability();

    let (printers_available, printers_count, printers_error) = match printers {
        Ok(items) => (true, items.len(), None),
        Err(err) => (false, 0, Some(err)),
    };

    let rt = tokio::runtime::Runtime::new().map_err(|e| format!("Tokio init error: {e}"))?;
    let ping_ms = rt.block_on(network::probe_latency_ms("1.1.1.1", 1200));

    let mut payload = serde_json::json!({
        "status": "ok",
        "suite": "SystemPulse",
        "is_elevated": is_elevated(),
        "topology": topo,
        "gpu": gpu_tel,
        "process_count": sample.raw_processes.len(),
        "cleaner_categories": cleaner.categories.len(),
        "cleaner_reclaimable_bytes": cleaner.total_reclaimable_bytes,
        "pnp_devices_count": drivers.total_devices,
        "pnp_problem_devices": drivers.problem_devices_count,
        "runtimes_count": drivers.runtimes.len(),
        "startup_items_count": tuner.startup_items.len(),
        "tweaks_count": tuner.tweaks.len(),
        "ping_ms": ping_ms,
        "snapshot_path": snapshot.snapshot_path().to_string_lossy(),
        "toolbox": {
            "system_health": {
                "available": health.warning.is_none(),
                "pending_reboot": health.pending_reboot,
                "disks_count": health.disks.len(),
                "minidump_count": health.minidump_count,
                "warning": health.warning,
            },
            "printing": {
                "available": printers_available,
                "printers_count": printers_count,
                "error": printers_error,
            },
            "security": {
                "available": protection.available,
                "antivirus_enabled": protection.antivirus_enabled,
                "realtime_enabled": protection.realtime_enabled,
                "firewall_profiles_count": protection.firewall_profiles_enabled.len(),
                "warning": protection.warning,
            },
            "software": software,
        },
    });
    redact_json_value(&mut payload);
    serde_json::to_string_pretty(&payload).map_err(|e| format!("JSON serialize error: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let app_dir = SnapshotManager::default_app_dir();
    init_logging(&app_dir);
    install_panic_hook(app_dir.clone());
    tracing::info!(start_minimized, "Starting SystemPulse GUI runtime");
    let initial_daemon = GameBoostDaemon::new_at(app_dir.clone());
    let initial_snapshot = CachedDashboard {
        snapshot: build_dashboard_snapshot(&initial_daemon),
        game_started_instant: initial_daemon.game_started_instant,
    };
    let daemon = Arc::new(Mutex::new(initial_daemon));
    let cached_snapshot = Arc::new(RwLock::new(initial_snapshot));
    let daemon_loop = Arc::clone(&daemon);
    let cache_loop = Arc::clone(&cached_snapshot);

    let app = tauri::Builder::default()
        .manage(AppState {
            app_dir,
            daemon: Arc::clone(&daemon),
            cached_snapshot: Arc::clone(&cached_snapshot),
            repair_running: Arc::new(AtomicBool::new(false)),
            disk_scan_cancel: Arc::new(AtomicBool::new(false)),
            disk_scan_in_progress: Arc::new(AtomicBool::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            commands::cmd_run_one_click_scan,
            commands::cmd_apply_one_click_care,
            commands::cmd_scan_cleaner,
            commands::cmd_execute_cleaner,
            commands::cmd_get_change_history,
            commands::cmd_get_protection_overview,
            commands::cmd_get_network_communications,
            commands::cmd_run_defender_maintenance,
            commands::cmd_list_winget_upgrades,
            commands::cmd_upgrade_winget_package,
            commands::cmd_list_winget_packages,
            commands::cmd_export_reinstall_manifest,
            commands::cmd_list_printers,
            commands::cmd_clear_printer_queue,
            commands::cmd_install_winget_package,
            commands::cmd_uninstall_winget_package,
            commands::cmd_get_system_health,
            commands::cmd_open_windows_update,
            commands::cmd_get_monthly_maintenance,
            commands::cmd_set_monthly_maintenance,
            commands::cmd_search_windows_updates,
            commands::cmd_install_windows_update,
            commands::cmd_scan_drivers,
            commands::cmd_export_driver_backup,
            commands::cmd_install_wua_drivers,
            commands::cmd_install_runtime,
            commands::cmd_drivers_search_catalogs,
            commands::cmd_drivers_download_candidate,
            commands::cmd_drivers_install_candidate,
            commands::cmd_get_tuner_overview,
            commands::cmd_get_performance_overview,
            commands::cmd_shutdown_wsl,
            commands::cmd_set_startup_enabled,
            commands::cmd_apply_system_tweak,
            commands::cmd_run_repair_tool,
            commands::cmd_scan_large_files,
            commands::cmd_cancel_large_file_scan,
            commands::cmd_reveal_in_explorer,
            commands::cmd_trash_file,
            commands::cmd_get_rescue_overview,
            commands::cmd_create_restore_point,
            commands::cmd_restore_driver_backup,
            commands::cmd_restore_registry_backup,
            commands::get_dashboard_snapshot,
            commands::set_turbo_profile_cmd,
            commands::toggle_manual_game_mode,
            commands::contain_process_now,
            commands::restore_process_now,
            commands::update_whitelist,
            commands::add_custom_game,
            commands::remove_custom_game,
            commands::update_config,
            commands::run_dns_benchmark,
            commands::apply_dns,
            commands::reset_dns,
            commands::set_network_feature,
            commands::get_session_history,
            commands::clear_session_history,
            commands::trigger_full_rollback,
            commands::set_gpu_preference,
            commands::elevate_to_admin,
            commands::open_main_window_cmd,
        ])
        .setup(move |app| {
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    if let Err(err) = win.close() {
                        tracing::warn!("Failed to close main window on minimized startup: {err}");
                    }
                }
            }

            let open_item =
                MenuItem::with_id(app, "open", "Abrir SystemPulse", true, None::<&str>)?;
            let toggle_item = MenuItem::with_id(
                app,
                "toggle_game",
                "Alternar GamePulse Turbo",
                true,
                None::<&str>,
            )?;
            let rollback_item = MenuItem::with_id(
                app,
                "rollback",
                "Restaurar Padrões (Rollback)",
                true,
                None::<&str>,
            )?;
            let quit_item =
                MenuItem::with_id(app, "quit", "Sair (Restaurar e Fechar)", true, None::<&str>)?;

            let tray_menu =
                Menu::with_items(app, &[&open_item, &toggle_item, &rollback_item, &quit_item])?;

            let icon_bytes = include_bytes!("../icons/32x32.png");
            let tray_icon = tauri::image::Image::from_bytes(icon_bytes)?;

            let tray_daemon = Arc::clone(&daemon);
            let tray_cache = Arc::clone(&cached_snapshot);
            TrayIconBuilder::with_id("systempulse-tray")
                .icon(tray_icon)
                .tooltip("SystemPulse — Suíte & GamePulse")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_or_focus_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(move |app_handle, event| match event.id().as_ref() {
                    "open" => open_or_focus_main_window(app_handle),
                    "toggle_game" => {
                        let d = Arc::clone(&tray_daemon);
                        let c = Arc::clone(&tray_cache);
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = tokio::task::spawn_blocking(move || match d.lock() {
                                Ok(mut guard) => {
                                    if guard.mode == GameModeState::Gaming {
                                        guard.manual_override = None;
                                        exit_gaming_mode(&mut guard);
                                    } else {
                                        guard.manual_override = Some("Modo Jogo Manual".into());
                                        enter_gaming_mode(
                                            &mut guard,
                                            None,
                                            "Modo Jogo Manual".into(),
                                            None,
                                            true,
                                        );
                                    }
                                    refresh_cached_snapshot(&c, &guard);
                                }
                                Err(err) => {
                                    tracing::error!(
                                        "Daemon mutex poisoned in tray toggle_game: {err}"
                                    );
                                }
                            })
                            .await
                            {
                                tracing::error!("Tray toggle_game task failed: {err}");
                            }
                        });
                    }
                    "rollback" => {
                        let d = Arc::clone(&tray_daemon);
                        let c = Arc::clone(&tray_cache);
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = tokio::task::spawn_blocking(move || match d.lock() {
                                Ok(mut guard) => {
                                    guard.manual_override = None;
                                    perform_full_rollback(&mut guard);
                                    refresh_cached_snapshot(&c, &guard);
                                }
                                Err(err) => {
                                    tracing::error!(
                                        "Daemon mutex poisoned in tray rollback: {err}"
                                    );
                                }
                            })
                            .await
                            {
                                tracing::error!("Tray rollback task failed: {err}");
                            }
                        });
                    }
                    "quit" => {
                        let d = Arc::clone(&tray_daemon);
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = tokio::task::spawn_blocking(move || match d.lock() {
                                Ok(mut guard) => {
                                    guard.manual_override = None;
                                    perform_full_rollback(&mut guard);
                                }
                                Err(err) => {
                                    tracing::error!("Daemon mutex poisoned in tray quit: {err}");
                                }
                            })
                            .await
                            {
                                tracing::error!("Tray quit rollback task failed: {err}");
                            }
                            SHOULD_EXIT.store(true, Ordering::SeqCst);
                            handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .build(app)?;

            tauri::async_runtime::spawn(async move {
                // Async startup initialization (dirty recovery, Task Scheduler autostart,
                // active DNS, MMCSS, initial GPU telemetry) without blocking Tauri setup.
                initialize_daemon_async(Arc::clone(&daemon_loop)).await;
                {
                    let d = Arc::clone(&daemon_loop);
                    let c = Arc::clone(&cache_loop);
                    if let Err(err) = tokio::task::spawn_blocking(move || match d.lock() {
                        Ok(guard) => refresh_cached_snapshot(&c, &guard),
                        Err(err) => {
                            tracing::error!(
                                "Daemon mutex poisoned during initial snapshot refresh: {err}"
                            );
                        }
                    })
                    .await
                    {
                        tracing::warn!("Initial snapshot refresh task failed: {err}");
                    }
                }

                loop {
                    let ping_ms = network::probe_latency_ms("1.1.1.1", 1000).await;
                    let (gpu_tel, gpu_procs) = tokio::task::spawn_blocking(gpu::query_gpu_snapshot)
                        .await
                        .unwrap_or_else(|err| {
                            tracing::warn!("GPU telemetry query task failed: {err}");
                            (GpuTelemetry::default(), HashMap::new())
                        });
                    let d_tick = Arc::clone(&daemon_loop);
                    let c_tick = Arc::clone(&cache_loop);
                    let sleep_ms = tokio::task::spawn_blocking(move || match d_tick.lock() {
                        Ok(mut guard) => {
                            run_background_tick(&mut guard, ping_ms, gpu_tel, gpu_procs);
                            refresh_cached_snapshot(&c_tick, &guard);
                            if guard.mode == GameModeState::Gaming {
                                2500
                            } else {
                                4500
                            }
                        }
                        Err(err) => {
                            tracing::error!("Daemon mutex poisoned in background tick: {err}");
                            4000
                        }
                    })
                    .await
                    .unwrap_or_else(|err| {
                        tracing::warn!("Background tick task failed: {err}");
                        4000
                    });
                    tokio::time::sleep(Duration::from_millis(sleep_ms)).await;
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Erro ao construir aplicação Tauri SystemPulse");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if !SHOULD_EXIT.load(Ordering::SeqCst) && code.is_none() {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate_self_test_schema(report: &serde_json::Value) -> Result<(), String> {
        let obj = report
            .as_object()
            .ok_or_else(|| "Self-test report must be a JSON object".to_string())?;

        let required_string_keys = ["status", "suite", "snapshot_path"];
        for key in required_string_keys {
            if !obj.get(key).and_then(|v| v.as_str()).is_some() {
                return Err(format!("Missing or non-string top-level key '{key}'"));
            }
        }

        if !obj.get("is_elevated").and_then(|v| v.as_bool()).is_some() {
            return Err("Missing or non-bool top-level key 'is_elevated'".to_string());
        }

        let required_u64_keys = [
            "process_count",
            "cleaner_categories",
            "cleaner_reclaimable_bytes",
            "pnp_devices_count",
            "pnp_problem_devices",
            "runtimes_count",
            "startup_items_count",
            "tweaks_count",
        ];
        for key in required_u64_keys {
            if !obj.get(key).and_then(|v| v.as_u64()).is_some() {
                return Err(format!("Missing or non-u64 top-level key '{key}'"));
            }
        }

        for key in ["topology", "gpu", "toolbox"] {
            if !obj.get(key).and_then(|v| v.as_object()).is_some() {
                return Err(format!("Missing or non-object top-level key '{key}'"));
            }
        }

        let toolbox = obj["toolbox"].as_object().unwrap();
        for sub in ["system_health", "printing", "security", "software"] {
            if !toolbox.get(sub).and_then(|v| v.as_object()).is_some() {
                return Err(format!("Missing or non-object toolbox.{sub}"));
            }
        }

        let health = toolbox["system_health"].as_object().unwrap();
        if health.get("available").and_then(|v| v.as_bool()).is_none()
            || health.get("disks_count").and_then(|v| v.as_u64()).is_none()
        {
            return Err("Invalid toolbox.system_health schema".to_string());
        }

        let printing = toolbox["printing"].as_object().unwrap();
        if printing
            .get("available")
            .and_then(|v| v.as_bool())
            .is_none()
            || printing
                .get("printers_count")
                .and_then(|v| v.as_u64())
                .is_none()
        {
            return Err("Invalid toolbox.printing schema".to_string());
        }

        let security = toolbox["security"].as_object().unwrap();
        if security
            .get("available")
            .and_then(|v| v.as_bool())
            .is_none()
            || security
                .get("firewall_profiles_count")
                .and_then(|v| v.as_u64())
                .is_none()
        {
            return Err("Invalid toolbox.security schema".to_string());
        }

        let software = toolbox["software"].as_object().unwrap();
        if software
            .get("winget_available")
            .and_then(|v| v.as_bool())
            .is_none()
        {
            return Err("Invalid toolbox.software schema".to_string());
        }

        Ok(())
    }

    #[test]
    fn redact_user_paths_masks_windows_usernames_and_preserves_system_paths() {
        assert_eq!(
            redact_user_paths(r"C:\Users\Alice\AppData\Roaming\SystemPulse\snapshot.json"),
            r"%USERPROFILE%\AppData\Roaming\SystemPulse\snapshot.json"
        );
        assert_eq!(
            redact_user_paths(r"c:\users\Bob_123\Desktop\report.json"),
            r"%USERPROFILE%\Desktop\report.json"
        );
        assert_eq!(
            redact_user_paths("D:/Users/Charlie/Documents/notes.txt"),
            r"%USERPROFILE%\Documents/notes.txt"
        );
        assert_eq!(redact_user_paths(r"C:\Users\Alice"), "%USERPROFILE%");
        assert_eq!(
            redact_user_paths(r"C:\Windows\System32\drivers\etc\hosts"),
            r"C:\Windows\System32\drivers\etc\hosts"
        );
        assert_eq!(
            redact_user_paths(r"%USERPROFILE%\AppData\Roaming\SystemPulse"),
            r"%USERPROFILE%\AppData\Roaming\SystemPulse"
        );
    }

    #[test]
    fn redact_user_paths_preserves_valid_json_escaping() {
        let raw_json =
            r#"{"snapshot_path":"C:\\Users\\Alice\\AppData\\Roaming\\SystemPulse\\snapshot.json"}"#;
        let redacted = redact_user_paths(raw_json);
        let parsed: serde_json::Value =
            serde_json::from_str(&redacted).expect("Redacted JSON must remain valid JSON");
        assert_eq!(
            parsed["snapshot_path"],
            r"%USERPROFILE%\AppData\Roaming\SystemPulse\snapshot.json"
        );
    }

    #[test]
    fn redact_user_paths_masks_current_env_userprofile() {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let trimmed = profile.trim_end_matches(['\\', '/']);
            if !trimmed.is_empty() {
                let sample = format!(r"{trimmed}\AppData\Roaming\SystemPulse\snapshot.json");
                let redacted = redact_user_paths(&sample);
                assert_eq!(
                    redacted,
                    r"%USERPROFILE%\AppData\Roaming\SystemPulse\snapshot.json"
                );
                assert!(
                    !redacted
                        .to_ascii_lowercase()
                        .contains(&trimmed.to_ascii_lowercase()),
                    "Redacted path still leaked USERPROFILE: {redacted}"
                );
            }
        }
    }

    #[test]
    fn self_test_schema_validation_and_recursive_redaction() {
        let mut payload = serde_json::json!({
            "status": "ok",
            "suite": "SystemPulse",
            "is_elevated": false,
            "topology": { "total_logical": 8 },
            "gpu": { "available": false },
            "process_count": 120,
            "cleaner_categories": 5,
            "cleaner_reclaimable_bytes": 1048576,
            "pnp_devices_count": 84,
            "pnp_problem_devices": 0,
            "runtimes_count": 4,
            "startup_items_count": 6,
            "tweaks_count": 9,
            "ping_ms": 14,
            "snapshot_path": r"C:\Users\SecretUser\AppData\Roaming\SystemPulse\snapshot.json",
            "toolbox": {
                "system_health": {
                    "available": true,
                    "pending_reboot": false,
                    "disks_count": 1,
                    "minidump_count": 0,
                    "warning": serde_json::Value::Null,
                },
                "printing": {
                    "available": true,
                    "printers_count": 2,
                    "error": serde_json::Value::Null,
                },
                "security": {
                    "available": true,
                    "antivirus_enabled": true,
                    "realtime_enabled": true,
                    "firewall_profiles_count": 3,
                    "warning": r"Checked C:\Users\SecretUser\AppData\Local\Temp",
                },
                "software": {
                    "winget_available": true,
                    "winget_version": "v1.9.25200",
                    "error": serde_json::Value::Null,
                },
            },
        });

        redact_json_value(&mut payload);
        validate_self_test_schema(&payload).expect("Self-test payload must match schema");

        let serialized = serde_json::to_string_pretty(&payload).expect("Must serialize cleanly");
        assert!(
            !serialized.contains("SecretUser"),
            "Serialized self-test report leaked username PII: {serialized}"
        );
        assert_eq!(
            payload["snapshot_path"],
            r"%USERPROFILE%\AppData\Roaming\SystemPulse\snapshot.json"
        );
        assert_eq!(
            payload["toolbox"]["security"]["warning"],
            r"Checked %USERPROFILE%\AppData\Local\Temp"
        );
    }
}
