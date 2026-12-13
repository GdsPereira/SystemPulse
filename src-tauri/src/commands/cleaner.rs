use crate::AppState;
use pulse_cleaner::{execute_cleaner, scan_cleaner, CleanPreview, CleanReport};
use tauri::State;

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
    let app_dir = state.app_dir.clone();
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
