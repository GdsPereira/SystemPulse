use crate::care_orchestrator::{
    apply_one_click_care, run_one_click_scan, OneClickFixReport, OneClickScanReport,
};
use crate::{open_or_focus_main_window, AppState, SHOULD_EXIT};
use pulse_cleaner::{execute_cleaner, scan_cleaner, CleanPreview, CleanReport};
use pulse_common::{relaunch_as_admin, set_run_at_startup, ScanProgressEvent};
use pulse_drivers::installer::{install_wua_drivers_safely, DriverInstallResult};
use pulse_drivers::pnp_inventory::enumerate_pnp_devices;
use pulse_drivers::runtimes::install_runtime_via_winget;
use pulse_drivers::{
    scan_full_drivers_with_wua, scan_local_drivers_and_runtimes, DriverSuiteSnapshot,
};
use pulse_gameboost::models::{DashboardSnapshot, DnsBenchmarkResult};
use pulse_gameboost::{
    build_dashboard_snapshot, enter_gaming_mode, exit_gaming_mode, game_watcher, governor, gpu,
    network, perform_full_rollback, set_turbo_profile, whitelist,
};
use pulse_safety::driver_backup::{DriverBackupManager, DriverBackupManifest};
use pulse_safety::reg_backup::RegBackupManager;
use pulse_safety::restore_point::{create_restore_point, RestorePointCreationResult};
use pulse_safety::snapshot::{AppConfig, SessionReport, TurboProfile};
use pulse_safety::{build_rescue_overview, RescueOverview};
use pulse_toolbox::disk_analyzer::{
    default_analysis_root, move_to_recycle_bin, reveal_in_explorer, scan_large_files,
    DiskAnalysisReport,
};
use pulse_toolbox::repair::{run_repair_tool, RepairRunResult, RepairToolId};
use pulse_tuner::startup::{set_startup_item_enabled, StartupScope};
use pulse_tuner::tweaks::apply_system_tweak;
use pulse_tuner::{get_performance_overview, get_tuner_overview, shutdown_wsl, PerformanceOverview, TunerOverview};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{Emitter, State};

// === 1-Click Care ===

#[tauri::command]
pub async fn cmd_run_one_click_scan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<OneClickScanReport, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let report = run_one_click_scan(&app_dir, |evt: ScanProgressEvent| {
        let _ = app.emit("care://progress", evt);
    })
    .await;
    Ok(report)
}

#[tauri::command]
pub async fn cmd_apply_one_click_care(
    clean_category_ids: Vec<String>,
    enable_safe_tweaks: bool,
    create_restore_point: bool,
    state: State<'_, AppState>,
) -> Result<OneClickFixReport, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    Ok(apply_one_click_care(
        clean_category_ids,
        enable_safe_tweaks,
        create_restore_point,
        &app_dir,
    )
    .await)
}

// === Deep Cleaner ===

#[tauri::command]
pub async fn cmd_scan_cleaner() -> Result<CleanPreview, String> {
    tokio::task::spawn_blocking(scan_cleaner)
        .await
        .map_err(|e| format!("Erro na thread de limpeza: {e}"))
}

#[tauri::command]
pub async fn cmd_execute_cleaner(
    selected_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<CleanReport, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    tokio::task::spawn_blocking(move || {
        let report = execute_cleaner(&selected_ids, &app_dir);
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "cleaner",
            &format!(
                "{} arquivos removidos; {} bytes liberados",
                report.files_deleted, report.bytes_freed
            ),
            true,
            false,
            None,
        );
        Ok(report)
    })
    .await
    .map_err(|e| format!("Erro ao executar limpeza: {e}"))?
}

#[tauri::command]
pub fn cmd_get_change_history(
    state: State<'_, AppState>,
) -> Result<Vec<pulse_safety::change_history::ChangeRecord>, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    pulse_safety::change_history::list_changes(&app_dir)
}

#[tauri::command]
pub async fn cmd_get_protection_overview(
) -> Result<pulse_toolbox::security::ProtectionOverview, String> {
    tokio::task::spawn_blocking(pulse_toolbox::security::get_protection_overview)
        .await
        .map_err(|e| format!("Falha consultando proteção: {e}"))
}

#[tauri::command]
pub async fn cmd_get_network_communications(
) -> Result<pulse_toolbox::security::NetworkCommunications, String> {
    tokio::task::spawn_blocking(pulse_toolbox::security::get_network_communications)
        .await
        .map_err(|e| format!("Falha consultando conexões de rede: {e}"))?
}

#[tauri::command]
pub async fn cmd_run_defender_maintenance(quick_scan: bool) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        pulse_toolbox::security::run_defender_maintenance(quick_scan)
    })
    .await
    .map_err(|e| format!("Falha executando manutenção do Defender: {e}"))?
}

#[tauri::command]
pub async fn cmd_list_winget_upgrades() -> Result<String, String> {
    tokio::task::spawn_blocking(pulse_toolbox::software::list_available_upgrades)
        .await
        .map_err(|e| format!("Falha consultando winget: {e}"))?
}

#[tauri::command]
pub async fn cmd_upgrade_winget_package(
    package_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let id = package_id.clone();
    let result =
        tokio::task::spawn_blocking(move || pulse_toolbox::software::upgrade_package(&package_id))
            .await
            .map_err(|e| format!("Falha atualizando aplicativo: {e}"))?;
    let success = result.is_ok();
    let summary = if success {
        "winget concluiu o comando de atualização"
    } else {
        "winget falhou; consulte a mensagem exibida"
    };
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "winget_upgrade",
        &format!("{id}: {summary}"),
        success,
        false,
        None,
    );
    result
}

#[tauri::command]
pub async fn cmd_list_winget_packages() -> Result<String, String> {
    tokio::task::spawn_blocking(pulse_toolbox::software::list_installed_packages)
        .await.map_err(|e| format!("Falha consultando programas: {e}"))?
}

#[tauri::command]
pub async fn cmd_export_reinstall_manifest(state: State<'_, AppState>) -> Result<String, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("Relógio do sistema inválido: {e}"))?
        .as_secs();
    let path = app_dir.join("reinstall-backups").join(format!("winget-{stamp}.json"));
    let audit_dir = app_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        pulse_toolbox::software::export_reinstall_manifest(&path)
    })
    .await
    .map_err(|e| format!("Falha exportando inventário: {e}"))?;
    let audit_summary = result.as_ref().map(String::as_str).unwrap_or("Falha ao exportar inventário de aplicativos");
    let _ = pulse_safety::change_history::record_change(
        &audit_dir,
        "reinstall_backup",
        audit_summary,
        result.is_ok(),
        false,
        None,
    );
    result
}

#[tauri::command]
pub async fn cmd_list_printers() -> Result<Vec<pulse_toolbox::printing::PrinterQueueItem>, String> {
    tokio::task::spawn_blocking(pulse_toolbox::printing::list_printers)
        .await
        .map_err(|e| format!("Falha consultando impressoras: {e}"))?
}

#[tauri::command]
pub async fn cmd_clear_printer_queue(
    printer_name: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let name = printer_name.clone();
    let result = tokio::task::spawn_blocking(move || pulse_toolbox::printing::clear_printer_queue(&printer_name))
        .await
        .map_err(|e| format!("Falha limpando fila: {e}"))?;
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "printer_queue_clear",
        &result.as_deref().map(|message| message.to_owned()).unwrap_or_else(|_| format!("Falha ao limpar fila de {name}")),
        result.is_ok(),
        false,
        None,
    );
    result
}

#[tauri::command]
pub async fn cmd_install_winget_package(package_id: String, state: State<'_, AppState>) -> Result<String, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let record_id = package_id.clone();
    let result = tokio::task::spawn_blocking(move || pulse_toolbox::software::install_package(&package_id))
        .await.map_err(|e| format!("Falha instalando programa: {e}"))?;
    let success = result.is_ok();
    let _ = pulse_safety::change_history::record_change(&app_dir, "winget_install", &format!("Pacote {record_id}: {}", if success { "instalação concluída" } else { "falha na instalação" }), success, false, None);
    result
}

#[tauri::command]
pub async fn cmd_uninstall_winget_package(package_id: String, state: State<'_, AppState>) -> Result<String, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let record_id = package_id.clone();
    let result = tokio::task::spawn_blocking(move || pulse_toolbox::software::uninstall_package(&package_id))
        .await.map_err(|e| format!("Falha desinstalando programa: {e}"))?;
    let success = result.is_ok();
    let _ = pulse_safety::change_history::record_change(&app_dir, "winget_uninstall", &format!("Pacote {record_id}: {}", if success { "desinstalação concluída" } else { "falha na desinstalação" }), success, false, None);
    result
}

#[tauri::command]
pub async fn cmd_get_system_health(
) -> Result<pulse_toolbox::system_health::SystemHealthOverview, String> {
    tokio::task::spawn_blocking(pulse_toolbox::system_health::get_system_health)
        .await
        .map_err(|e| format!("Falha lendo diagnóstico do Windows: {e}"))
}

#[tauri::command]
pub fn cmd_open_windows_update() -> Result<(), String> {
    pulse_toolbox::system_health::open_windows_update()
}

#[tauri::command]
pub fn cmd_get_monthly_maintenance() -> bool {
    pulse_toolbox::system_health::monthly_maintenance_enabled()
}

#[tauri::command]
pub fn cmd_set_monthly_maintenance(
    enable: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let result = pulse_toolbox::system_health::configure_monthly_maintenance(enable);
    let summary = if enable {
        "manutenção mensal ativada"
    } else {
        "manutenção mensal desativada"
    };
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "maintenance_schedule",
        summary,
        result.is_ok(),
        true,
        Some("Altere esta opção no Centro de Resgate."),
    );
    result
}

#[tauri::command]
pub async fn cmd_search_windows_updates() -> Result<Vec<pulse_toolbox::windows_update::WindowsUpdateItem>, String> {
    tokio::task::spawn_blocking(pulse_toolbox::windows_update::search_updates)
        .await.map_err(|e| format!("Falha na busca do Windows Update: {e}"))?
}

#[tauri::command]
pub async fn cmd_install_windows_update(update_id: String, state: State<'_, AppState>) -> Result<pulse_toolbox::windows_update::WindowsUpdateInstallResult, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let result = tokio::task::spawn_blocking(move || pulse_toolbox::windows_update::install_update(&update_id))
        .await.map_err(|e| format!("Falha instalando atualização: {e}"))?;
    if let Ok(report) = &result {
        let _ = pulse_safety::change_history::record_change(&app_dir, "windows_update", &format!("Atualização {}: código {}; reinício requerido: {}", report.update_id, report.result_code, report.reboot_required), report.result_code == 2, false, None);
    }
    result
}

// === Drivers & Runtimes ===

#[tauri::command]
pub async fn cmd_scan_drivers(include_wua_online: bool) -> Result<DriverSuiteSnapshot, String> {
    tokio::task::spawn_blocking(move || {
        if include_wua_online {
            scan_full_drivers_with_wua()
        } else {
            scan_local_drivers_and_runtimes()
        }
    })
    .await
    .map_err(|e| format!("Erro na varredura de drivers: {e}"))
}

#[tauri::command]
pub async fn cmd_export_driver_backup(
    device_name: String,
    hardware_id: String,
    inf_name: String,
    driver_version: String,
    driver_date: String,
    state: State<'_, AppState>,
) -> Result<DriverBackupManifest, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    tokio::task::spawn_blocking(move || {
        DriverBackupManager::new(&app_dir).export_driver(
            &device_name,
            &hardware_id,
            &inf_name,
            &driver_version,
            &driver_date,
        )
    })
    .await
    .map_err(|e| format!("Erro ao exportar driver: {e}"))?
}

#[tauri::command]
pub async fn cmd_install_wua_drivers(
    update_ids: Vec<String>,
    matched_inf_names: Vec<String>,
    state: State<'_, AppState>,
) -> Result<DriverInstallResult, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let requested = update_ids.len();
    let record_dir = app_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        let devices = enumerate_pnp_devices();
        install_wua_drivers_safely(&update_ids, &devices, &matched_inf_names, &app_dir)
    })
    .await
    .map_err(|e| format!("Erro ao instalar drivers: {e}"))?;
    if let Ok(report) = &result {
        let _ = pulse_safety::change_history::record_change(
            &record_dir,
            "driver_update",
            &format!(
                "{} driver(s) instalados de {requested}; {} backup(s) exportado(s)",
                report.installed_count, report.backups_exported
            ),
            report.installed_count > 0,
            false,
            None,
        );
    }
    result
}

#[tauri::command]
pub async fn cmd_install_runtime(
    winget_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let record_id = winget_id.clone();
    let result = tokio::task::spawn_blocking(move || install_runtime_via_winget(&winget_id))
        .await
        .map_err(|e| format!("Erro ao instalar runtime: {e}"))?;
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "runtime_install",
        &format!(
            "Runtime {record_id}: {}",
            if result.is_ok() {
                "instalação solicitada"
            } else {
                "falha na instalação"
            }
        ),
        result.is_ok(),
        false,
        None,
    );
    result
}

// === Startup & System Tuner ===

#[tauri::command]
pub async fn cmd_get_tuner_overview() -> Result<TunerOverview, String> {
    tokio::task::spawn_blocking(get_tuner_overview)
        .await
        .map_err(|e| format!("Erro ao carregar Startup/Tweaks: {e}"))
}

#[tauri::command]
pub async fn cmd_get_performance_overview() -> Result<PerformanceOverview, String> {
    tokio::task::spawn_blocking(get_performance_overview)
        .await
        .map_err(|e| format!("Erro ao consultar desempenho do sistema: {e}"))
}

#[tauri::command]
pub async fn cmd_shutdown_wsl(state: State<'_, AppState>) -> Result<String, String> {
    let app_dir = {
        let guard = state.daemon.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let result = tokio::task::spawn_blocking(shutdown_wsl)
        .await
        .map_err(|e| format!("Erro ao encerrar WSL: {e}"))?;
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "wsl_shutdown",
        result.as_deref().unwrap_or("Falha ao encerrar WSL"),
        result.is_ok(),
        false,
        None,
    );
    result
}

#[tauri::command]
pub fn cmd_set_startup_enabled(
    scope: StartupScope,
    name: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let result = set_startup_item_enabled(scope, &name, enabled);
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "startup_item",
        &format!(
            "{}: {}",
            name,
            if enabled { "ativado" } else { "desativado" }
        ),
        result.is_ok(),
        true,
        Some("Altere o mesmo item novamente na página Acelerar & Boot."),
    );
    result
}

#[tauri::command]
pub async fn cmd_apply_system_tweak(
    id: String,
    enable: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let record_id = id.clone();
    let record_dir = app_dir.clone();
    let result = tokio::task::spawn_blocking(move || apply_system_tweak(&id, enable, &app_dir))
        .await
        .map_err(|e| format!("Erro ao aplicar tweak: {e}"))?;
    let success = result.is_ok();
    let summary = if success {
        "ajuste aplicado"
    } else {
        "ajuste falhou"
    };
    let _ = pulse_safety::change_history::record_change(
        &record_dir,
        "system_tweak",
        &format!(
            "{record_id}: {} ({summary})",
            if enable { "ativado" } else { "desativado" }
        ),
        success,
        true,
        Some("Reverta o estado na página Acelerar & Boot."),
    );
    result
}

// === Toolbox ===

#[tauri::command]
pub async fn cmd_run_repair_tool(
    tool: RepairToolId,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<RepairRunResult, String> {
    let lock = state.repair_running.clone();
    let result = run_repair_tool(tool.clone(), lock, move |line| {
        let _ = app.emit("toolbox://log", line);
    })
    .await;
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let success = result.as_ref().is_ok_and(|report| report.success);
    let name = format!("{tool:?}");
    let summary = if success {
        "reparo concluído"
    } else {
        "reparo falhou ou exige atenção"
    };
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "repair_tool",
        &format!("{name}: {summary}"),
        success,
        false,
        None,
    );
    result
}

#[tauri::command]
pub async fn cmd_scan_large_files(
    root_path: Option<String>,
    min_mb: u64,
    state: State<'_, AppState>,
) -> Result<DiskAnalysisReport, String> {
    state.disk_scan_cancel.store(false, Ordering::SeqCst);
    let cancel = state.disk_scan_cancel.clone();
    let root = root_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_analysis_root);
    let min_bytes = min_mb.max(10) * 1024 * 1024;
    tokio::task::spawn_blocking(move || scan_large_files(&root, min_bytes, 100, &cancel))
        .await
        .map_err(|e| format!("Erro no analisador de disco: {e}"))
}

#[tauri::command]
pub fn cmd_cancel_large_file_scan(state: State<'_, AppState>) {
    state.disk_scan_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn cmd_reveal_in_explorer(path: String) -> Result<(), String> {
    reveal_in_explorer(&path)
}

#[tauri::command]
pub fn cmd_trash_file(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let result = move_to_recycle_bin(&path);
    let _ = pulse_safety::change_history::record_change(
        &app_dir,
        "trash_file",
        if result.is_ok() {
            "Arquivo enviado para a Lixeira."
        } else {
            "Falha ao enviar arquivo para a Lixeira."
        },
        result.is_ok(),
        true,
        Some("Restaure o arquivo pela Lixeira do Windows."),
    );
    result
}

// === Rescue Center ===

#[tauri::command]
pub async fn cmd_get_rescue_overview(state: State<'_, AppState>) -> Result<RescueOverview, String> {
    let snapshot_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    let guard_state = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.state.clone()
    };
    tokio::task::spawn_blocking(move || {
        let mut mgr = pulse_safety::snapshot::SnapshotManager::new_at(snapshot_dir);
        mgr.state = guard_state;
        build_rescue_overview(&mgr)
    })
    .await
    .map_err(|e| format!("Erro ao carregar Centro de Resgate: {e}"))
}

#[tauri::command]
pub async fn cmd_create_restore_point(
    description: Option<String>,
) -> Result<RestorePointCreationResult, String> {
    let desc = description
        .unwrap_or_else(|| "SystemPulse — Ponto Manual".into())
        .trim()
        .to_string();
    tokio::task::spawn_blocking(move || create_restore_point(&desc))
        .await
        .map_err(|e| format!("Erro ao criar ponto de restauração: {e}"))
}

#[tauri::command]
pub async fn cmd_restore_driver_backup(
    id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    tokio::task::spawn_blocking(move || DriverBackupManager::new(&app_dir).restore_backup(&id))
        .await
        .map_err(|e| format!("Erro ao restaurar driver: {e}"))?
}

#[tauri::command]
pub async fn cmd_restore_registry_backup(
    id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = {
        let guard = state
            .daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.snapshot.base_dir().to_path_buf()
    };
    tokio::task::spawn_blocking(move || RegBackupManager::new(&app_dir).restore_backup(&id))
        .await
        .map_err(|e| format!("Erro ao restaurar registro: {e}"))?
}

// === GamePulse Integrated Commands ===

#[tauri::command]
pub fn get_dashboard_snapshot(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    let guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(build_dashboard_snapshot(&guard))
}

#[tauri::command]
pub fn set_turbo_profile_cmd(
    profile: TurboProfile,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    set_turbo_profile(&mut guard, profile);
    Ok(build_dashboard_snapshot(&guard))
}

#[tauri::command]
pub fn toggle_manual_game_mode(
    active: bool,
    target_name: Option<String>,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    if active {
        let label = target_name
            .unwrap_or_else(|| "Modo Jogo Manual".to_string())
            .trim()
            .to_string();
        let label = if label.is_empty() {
            "Modo Jogo Manual".to_string()
        } else {
            label
        };
        guard.config.turbo_profile = TurboProfile::Gaming;
        guard.snapshot.save_config(&guard.config);
        guard.manual_override = Some(label.clone());
        enter_gaming_mode(&mut guard, None, label, None, true);
    } else {
        guard.manual_override = None;
        exit_gaming_mode(&mut guard);
    }
    Ok(build_dashboard_snapshot(&guard))
}

#[tauri::command]
pub fn contain_process_now(pid: u32, state: State<'_, AppState>) -> Result<String, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    let active_pid = guard.active_game.as_ref().and_then(|g| g.pid);
    let self_pid = std::process::id();
    let proc_info = guard
        .last_metrics
        .iter()
        .find(|m| m.pid == pid)
        .map(|m| (m.exe_name.clone(), m.exe_path.clone()))
        .ok_or_else(|| format!("Processo PID {pid} não encontrado na amostra atual."))?;

    let fg_pid = game_watcher::get_foreground_pid();
    if whitelist::is_protected_process(
        &proc_info.0,
        proc_info.1.as_deref(),
        pid,
        active_pid,
        fg_pid,
        self_pid,
        &guard.config.user_whitelist,
        &guard.config.custom_games,
    ) {
        return Err(format!(
            "'{}' é protegido e não pode ser contido.",
            proc_info.0
        ));
    }

    let bg_mask = guard.topology.background_target_mask;
    let DaemonParts {
        snapshot,
        contained_pids,
    } = DaemonParts::split(&mut guard);
    governor::contain_process(pid, &proc_info.0, bg_mask, snapshot)?;
    contained_pids.insert(pid);
    guard.last_status_message = Some(format!(
        "{} (PID {pid}) contido: EcoQoS + Prioridade Baixa + E-Cores.",
        proc_info.0
    ));
    Ok(guard.last_status_message.clone().unwrap_or_default())
}

struct DaemonParts<'a> {
    snapshot: &'a mut pulse_safety::snapshot::SnapshotManager,
    contained_pids: &'a mut std::collections::HashSet<u32>,
}

impl<'a> DaemonParts<'a> {
    fn split(d: &'a mut pulse_gameboost::GameBoostDaemon) -> Self {
        Self {
            snapshot: &mut d.snapshot,
            contained_pids: &mut d.contained_pids,
        }
    }
}

#[tauri::command]
pub fn restore_process_now(pid: u32, state: State<'_, AppState>) -> Result<String, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    let orig = guard
        .snapshot
        .state
        .throttled_processes
        .get(&pid)
        .cloned()
        .ok_or_else(|| format!("PID {pid} não possui alteração pendente."))?;
    governor::restore_process(pid, &orig)?;
    guard.snapshot.remove_process_record(pid);
    guard.contained_pids.remove(&pid);
    let msg = format!("Processo '{}' (PID {pid}) restaurado.", orig.exe_name);
    guard.last_status_message = Some(msg.clone());
    Ok(msg)
}

#[tauri::command]
pub fn update_whitelist(
    entries: Vec<String>,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    guard.config.user_whitelist = entries
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    guard.snapshot.save_config(&guard.config);
    Ok(guard.config.clone())
}

#[tauri::command]
pub fn add_custom_game(exe_name: String, state: State<'_, AppState>) -> Result<AppConfig, String> {
    let clean = exe_name.trim().to_ascii_lowercase();
    if clean.is_empty() || !clean.ends_with(".exe") {
        return Err("Informe o nome completo do executável (ex: meujogo.exe).".into());
    }
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    if !guard.config.custom_games.iter().any(|g| g == &clean) {
        guard.config.custom_games.push(clean);
        guard.snapshot.save_config(&guard.config);
    }
    Ok(guard.config.clone())
}

#[tauri::command]
pub fn remove_custom_game(
    exe_name: String,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    guard
        .config
        .custom_games
        .retain(|g| !g.eq_ignore_ascii_case(&exe_name));
    guard.snapshot.save_config(&guard.config);
    Ok(guard.config.clone())
}

#[tauri::command]
pub fn update_config(config: AppConfig, state: State<'_, AppState>) -> Result<AppConfig, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    if config.run_at_startup != guard.config.run_at_startup {
        set_run_at_startup(config.run_at_startup)?;
    }
    guard.config = config;
    guard.snapshot.save_config(&guard.config);
    Ok(guard.config.clone())
}

#[tauri::command]
pub async fn run_dns_benchmark() -> Result<Vec<DnsBenchmarkResult>, String> {
    Ok(network::benchmark_dns_providers().await)
}

#[tauri::command]
pub fn apply_dns(
    primary: String,
    secondary: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    network::apply_dns_provider(&primary, &secondary, &mut guard.snapshot)?;
    let (_, servers) = network::read_active_dns_servers();
    guard.network.active_dns = servers;
    let msg = format!("DNS alterado para {primary} / {secondary}.");
    guard.last_status_message = Some(msg.clone());
    Ok(msg)
}

#[tauri::command]
pub fn reset_dns(state: State<'_, AppState>) -> Result<String, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    network::restore_dns(&mut guard.snapshot);
    let (_, servers) = network::read_active_dns_servers();
    guard.network.active_dns = servers;
    let msg = "DNS restaurado para o padrão original / DHCP.".to_string();
    guard.last_status_message = Some(msg.clone());
    Ok(msg)
}

#[tauri::command]
pub fn set_network_feature(
    feature: String,
    enable: bool,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    match feature.as_str() {
        "mmcss" => {
            if enable {
                network::apply_mmcss_tuning(&mut guard.snapshot)?;
                guard.network.mmcss_active = true;
            } else {
                network::restore_mmcss_tuning(&mut guard.snapshot);
                guard.network.mmcss_active = false;
            }
        }
        "wifi_scan" => {
            network::set_wifi_scan_suppression(enable, &mut guard.snapshot)?;
            guard.network.wifi_scan_suppressed = enable;
        }
        _ => return Err(format!("Recurso de rede desconhecido: {feature}")),
    }
    Ok(build_dashboard_snapshot(&guard))
}

#[tauri::command]
pub fn get_session_history(state: State<'_, AppState>) -> Result<Vec<SessionReport>, String> {
    let guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(guard.snapshot.load_history())
}

#[tauri::command]
pub fn clear_session_history(state: State<'_, AppState>) -> Result<(), String> {
    let guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    guard.snapshot.clear_history();
    Ok(())
}

#[tauri::command]
pub fn trigger_full_rollback(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    guard.manual_override = None;
    perform_full_rollback(&mut guard);
    guard.last_status_message =
        Some("Rollback completo executado. Configurações do Windows restauradas.".into());
    Ok(build_dashboard_snapshot(&guard))
}

#[tauri::command]
pub fn set_gpu_preference(
    exe_path: String,
    preference: u32,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let mut guard = state
        .daemon
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?;
    let msg = gpu::set_app_gpu_preference(&exe_path, preference, &mut guard.snapshot)?;
    guard.last_status_message = Some(msg.clone());
    Ok(msg)
}

#[tauri::command]
pub fn elevate_to_admin(
    active_page: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    relaunch_as_admin(active_page.as_deref())?;
    if let Ok(mut guard) = state.daemon.lock() {
        guard.manual_override = None;
        perform_full_rollback(&mut guard);
    }
    SHOULD_EXIT.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn open_main_window_cmd(app: tauri::AppHandle) {
    open_or_focus_main_window(&app);
}
