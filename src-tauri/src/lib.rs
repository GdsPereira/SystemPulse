pub mod care_orchestrator;
pub mod commands;

use pulse_cleaner::scan_cleaner;
use pulse_common::is_elevated;
use pulse_drivers::scan_local_drivers_and_runtimes;
use pulse_gameboost::models::{GameModeState, GpuTelemetry};
use pulse_gameboost::{
    enter_gaming_mode, exit_gaming_mode, game_watcher, gpu, network, perform_full_rollback,
    run_background_tick, topology, GameBoostDaemon,
};
use pulse_safety::snapshot::{AppConfig, SnapshotManager};
use pulse_tuner::get_tuner_overview;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

pub static SHOULD_EXIT: AtomicBool = AtomicBool::new(false);

pub struct AppState {
    pub daemon: Arc<Mutex<GameBoostDaemon>>,
    pub repair_running: Arc<AtomicBool>,
    pub disk_scan_cancel: Arc<AtomicBool>,
}

pub fn open_or_focus_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    } else {
        let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
            .title("SystemPulse — Manutenção, Drivers & GamePulse")
            .inner_size(1220.0, 780.0)
            .min_inner_size(980.0, 640.0)
            .resizable(true)
            .build();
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

    let rt = tokio::runtime::Runtime::new().map_err(|e| format!("Tokio init error: {e}"))?;
    let ping_ms = rt.block_on(network::probe_latency_ms("1.1.1.1", 1200));

    let payload = serde_json::json!({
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
    });
    serde_json::to_string_pretty(&payload).map_err(|e| format!("JSON serialize error: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let daemon = Arc::new(Mutex::new(GameBoostDaemon::new()));
    let daemon_loop = Arc::clone(&daemon);

    let app = tauri::Builder::default()
        .manage(AppState {
            daemon: Arc::clone(&daemon),
            repair_running: Arc::new(AtomicBool::new(false)),
            disk_scan_cancel: Arc::new(AtomicBool::new(false)),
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
                    let _ = win.close();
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
                        if let Ok(mut guard) = tray_daemon.lock() {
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
                        }
                    }
                    "rollback" => {
                        if let Ok(mut guard) = tray_daemon.lock() {
                            guard.manual_override = None;
                            perform_full_rollback(&mut guard);
                        }
                    }
                    "quit" => {
                        if let Ok(mut guard) = tray_daemon.lock() {
                            guard.manual_override = None;
                            perform_full_rollback(&mut guard);
                        }
                        SHOULD_EXIT.store(true, Ordering::SeqCst);
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            tauri::async_runtime::spawn(async move {
                loop {
                    let ping_ms = network::probe_latency_ms("1.1.1.1", 1000).await;
                    let (gpu_tel, gpu_procs) = tokio::task::spawn_blocking(gpu::query_gpu_snapshot)
                        .await
                        .unwrap_or_else(|_| (GpuTelemetry::default(), HashMap::new()));
                    let sleep_ms = {
                        if let Ok(mut guard) = daemon_loop.lock() {
                            run_background_tick(&mut guard, ping_ms, gpu_tel, gpu_procs);
                            if guard.mode == GameModeState::Gaming {
                                2500
                            } else {
                                4500
                            }
                        } else {
                            4000
                        }
                    };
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
