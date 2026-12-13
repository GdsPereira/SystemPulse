use crate::AppState;
use pulse_drivers::installer::{
    download_driver_candidate, install_driver_candidate, install_wua_drivers_safely,
    CandidateDownloadResult, CandidateInstallResult, DriverInstallResult,
};
use pulse_drivers::pnp_inventory::enumerate_pnp_devices;
use pulse_drivers::providers::{search_all_catalogs, CatalogSearchReport, DriverCandidate};
use pulse_drivers::runtimes::install_runtime_via_winget;
use pulse_drivers::system_identity::detect_system_identity;
use pulse_drivers::{
    scan_full_drivers_with_wua, scan_local_drivers_and_runtimes, DriverSuiteSnapshot,
};
use pulse_safety::driver_backup::{DriverBackupManager, DriverBackupManifest};
use tauri::State;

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
    let app_dir = state.app_dir.clone();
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
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let requested = update_ids.len();
        let devices = enumerate_pnp_devices();
        let result =
            install_wua_drivers_safely(&update_ids, &devices, &matched_inf_names, &app_dir);
        if let Ok(report) = &result {
            let _ = pulse_safety::change_history::record_change(
                &app_dir,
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
    })
    .await
    .map_err(|e| format!("Erro ao instalar drivers: {e}"))?
}

#[tauri::command]
pub async fn cmd_install_runtime(
    winget_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let record_id = winget_id.clone();
        let result = install_runtime_via_winget(&winget_id);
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
    })
    .await
    .map_err(|e| format!("Erro ao instalar runtime: {e}"))?
}

#[tauri::command]
pub async fn cmd_drivers_search_catalogs(
    include_online: Option<bool>,
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<CatalogSearchReport, String> {
    let app_dir = state.app_dir.clone();
    let online = include_online.unwrap_or(true);
    let refresh = force_refresh.unwrap_or(false);

    let (devices, identity) = tokio::task::spawn_blocking(|| {
        let devices = enumerate_pnp_devices();
        let identity = detect_system_identity();
        (devices, identity)
    })
    .await
    .map_err(|e| format!("Erro ao coletar inventário PnP/SMBIOS: {e}"))?;

    Ok(search_all_catalogs(&devices, &identity, &app_dir, online, refresh).await)
}

#[tauri::command]
pub async fn cmd_drivers_download_candidate(
    candidate: DriverCandidate,
    state: State<'_, AppState>,
) -> Result<CandidateDownloadResult, String> {
    let dest_dir = state.app_dir.join("downloads").join("drivers");
    download_driver_candidate(&candidate, &dest_dir).await
}

#[tauri::command]
pub async fn cmd_drivers_install_candidate(
    candidate: DriverCandidate,
    state: State<'_, AppState>,
) -> Result<CandidateInstallResult, String> {
    let app_dir = state.app_dir.clone();
    let staging_root = app_dir.join("staging");
    let dev_name = candidate.device_name.clone();
    let cand_ver = candidate.candidate_version.clone();

    let result = install_driver_candidate(&candidate, &app_dir, &staging_root).await;
    if let Ok(report) = &result {
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "driver_candidate_install",
            &format!(
                "Driver '{dev_name}' ({cand_ver}): instalado={}, reboot={}",
                report.installed, report.reboot_required
            ),
            report.installed,
            false,
            report.backup_id.as_deref(),
        );
    }
    result
}
