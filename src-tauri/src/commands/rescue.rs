use crate::AppState;
use pulse_safety::driver_backup::DriverBackupManager;
use pulse_safety::reg_backup::RegBackupManager;
use pulse_safety::restore_point::{create_restore_point, RestorePointCreationResult};
use pulse_safety::snapshot::SnapshotManager;
use pulse_safety::{build_rescue_overview, RescueOverview};
use tauri::State;

#[tauri::command]
pub async fn cmd_get_change_history(
    state: State<'_, AppState>,
) -> Result<Vec<pulse_safety::change_history::ChangeRecord>, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || pulse_safety::change_history::list_changes(&app_dir))
        .await
        .map_err(|e| format!("Falha ao ler histórico de alterações: {e}"))?
}

#[tauri::command]
pub async fn cmd_get_rescue_overview(state: State<'_, AppState>) -> Result<RescueOverview, String> {
    let snapshot_dir = state.app_dir.clone();
    let cached_state = state
        .cached_snapshot
        .read()
        .ok()
        .map(|g| g.snapshot.snapshot_state.clone());
    tokio::task::spawn_blocking(move || {
        let mut mgr = SnapshotManager::new_at(snapshot_dir);
        if let Some(st) = cached_state {
            mgr.state = st;
        }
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
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || DriverBackupManager::new(&app_dir).restore_backup(&id))
        .await
        .map_err(|e| format!("Erro ao restaurar driver: {e}"))?
}

#[tauri::command]
pub async fn cmd_restore_registry_backup(
    id: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || RegBackupManager::new(&app_dir).restore_backup(&id))
        .await
        .map_err(|e| format!("Erro ao restaurar registro: {e}"))?
}
