use crate::AppState;
use pulse_toolbox::disk_analyzer::{
    default_analysis_root, move_to_recycle_bin, reveal_in_explorer, scan_large_files,
    DiskAnalysisReport,
};
use pulse_toolbox::repair::{run_repair_tool, RepairRunResult, RepairToolId};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};

struct AtomicBoolResetGuard(Arc<AtomicBool>);

impl Drop for AtomicBoolResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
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
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let id = package_id.clone();
        let result = pulse_toolbox::software::upgrade_package(&package_id);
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
    })
    .await
    .map_err(|e| format!("Falha atualizando aplicativo: {e}"))?
}

#[tauri::command]
pub async fn cmd_list_winget_packages() -> Result<String, String> {
    tokio::task::spawn_blocking(pulse_toolbox::software::list_installed_packages)
        .await
        .map_err(|e| format!("Falha consultando programas: {e}"))?
}

#[tauri::command]
pub async fn cmd_export_reinstall_manifest(state: State<'_, AppState>) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("Relógio do sistema inválido: {e}"))?
        .as_secs();
    let path = app_dir
        .join("reinstall-backups")
        .join(format!("winget-{stamp}.json"));
    tokio::task::spawn_blocking(move || {
        let result = pulse_toolbox::software::export_reinstall_manifest(&path);
        let audit_summary = result
            .as_ref()
            .map(String::as_str)
            .unwrap_or("Falha ao exportar inventário de aplicativos");
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "reinstall_backup",
            audit_summary,
            result.is_ok(),
            false,
            None,
        );
        result
    })
    .await
    .map_err(|e| format!("Falha exportando inventário: {e}"))?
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
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let name = printer_name.clone();
        let result = pulse_toolbox::printing::clear_printer_queue(&printer_name);
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "printer_queue_clear",
            &result
                .as_deref()
                .map(|message| message.to_owned())
                .unwrap_or_else(|_| format!("Falha ao limpar fila de {name}")),
            result.is_ok(),
            false,
            None,
        );
        result
    })
    .await
    .map_err(|e| format!("Falha limpando fila: {e}"))?
}

#[tauri::command]
pub async fn cmd_install_winget_package(
    package_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let record_id = package_id.clone();
        let result = pulse_toolbox::software::install_package(&package_id);
        let success = result.is_ok();
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "winget_install",
            &format!(
                "Pacote {record_id}: {}",
                if success {
                    "instalação concluída"
                } else {
                    "falha na instalação"
                }
            ),
            success,
            false,
            None,
        );
        result
    })
    .await
    .map_err(|e| format!("Falha instalando programa: {e}"))?
}

#[tauri::command]
pub async fn cmd_uninstall_winget_package(
    package_id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let record_id = package_id.clone();
        let result = pulse_toolbox::software::uninstall_package(&package_id);
        let success = result.is_ok();
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "winget_uninstall",
            &format!(
                "Pacote {record_id}: {}",
                if success {
                    "desinstalação concluída"
                } else {
                    "falha na desinstalação"
                }
            ),
            success,
            false,
            None,
        );
        result
    })
    .await
    .map_err(|e| format!("Falha desinstalando programa: {e}"))?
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
pub async fn cmd_get_monthly_maintenance() -> Result<bool, String> {
    tokio::task::spawn_blocking(pulse_toolbox::system_health::monthly_maintenance_enabled)
        .await
        .map_err(|e| format!("Falha consultando manutenção mensal: {e}"))
}

#[tauri::command]
pub async fn cmd_set_monthly_maintenance(
    enable: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| format!("Falha configurando manutenção mensal: {e}"))?
}

#[tauri::command]
pub async fn cmd_search_windows_updates(
) -> Result<Vec<pulse_toolbox::windows_update::WindowsUpdateItem>, String> {
    tokio::task::spawn_blocking(pulse_toolbox::windows_update::search_updates)
        .await
        .map_err(|e| format!("Falha na busca do Windows Update: {e}"))?
}

#[tauri::command]
pub async fn cmd_install_windows_update(
    update_id: String,
    state: State<'_, AppState>,
) -> Result<pulse_toolbox::windows_update::WindowsUpdateInstallResult, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let result = pulse_toolbox::windows_update::install_update(&update_id);
        if let Ok(report) = &result {
            let _ = pulse_safety::change_history::record_change(
                &app_dir,
                "windows_update",
                &format!(
                    "Atualização {}: código {}; reinício requerido: {}",
                    report.update_id, report.result_code, report.reboot_required
                ),
                report.result_code == 2,
                false,
                None,
            );
        }
        result
    })
    .await
    .map_err(|e| format!("Falha instalando atualização: {e}"))?
}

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
    let app_dir = state.app_dir.clone();
    let success = result.as_ref().is_ok_and(|report| report.success);
    let name = format!("{tool:?}");
    let summary = if success {
        "reparo concluído"
    } else {
        "reparo falhou ou exige atenção"
    };
    let _ = tokio::task::spawn_blocking(move || {
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "repair_tool",
            &format!("{name}: {summary}"),
            success,
            false,
            None,
        );
    })
    .await;
    result
}

#[tauri::command]
pub async fn cmd_scan_large_files(
    root_path: Option<String>,
    min_mb: u64,
    state: State<'_, AppState>,
) -> Result<DiskAnalysisReport, String> {
    if state
        .disk_scan_in_progress
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(
            "Uma varredura de disco já está em andamento. Aguarde ou cancele antes de iniciar outra."
                .into(),
        );
    }
    let _in_progress_guard = AtomicBoolResetGuard(Arc::clone(&state.disk_scan_in_progress));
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
pub async fn cmd_trash_file(path: String, state: State<'_, AppState>) -> Result<(), String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| format!("Erro ao mover arquivo para a Lixeira: {e}"))?
}
