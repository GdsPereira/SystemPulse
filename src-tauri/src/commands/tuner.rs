use crate::AppState;
use pulse_tuner::startup::{set_startup_item_enabled, StartupScope};
use pulse_tuner::tweaks::apply_system_tweak;
use pulse_tuner::{
    get_performance_overview, get_tuner_overview, shutdown_wsl, PerformanceOverview, TunerOverview,
};
use tauri::State;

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
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let result = shutdown_wsl();
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
            "wsl_shutdown",
            result.as_deref().unwrap_or("Falha ao encerrar WSL"),
            result.is_ok(),
            false,
            None,
        );
        result
    })
    .await
    .map_err(|e| format!("Erro ao encerrar WSL: {e}"))?
}

#[tauri::command]
pub async fn cmd_set_startup_enabled(
    scope: StartupScope,
    name: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| format!("Erro ao alterar item de inicialização: {e}"))?
}

#[tauri::command]
pub async fn cmd_apply_system_tweak(
    id: String,
    enable: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || {
        let record_id = id.clone();
        let result = apply_system_tweak(&id, enable, &app_dir);
        let success = result.is_ok();
        let summary = if success {
            "ajuste aplicado"
        } else {
            "ajuste falhou"
        };
        let _ = pulse_safety::change_history::record_change(
            &app_dir,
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
    })
    .await
    .map_err(|e| format!("Erro ao aplicar tweak: {e}"))?
}
