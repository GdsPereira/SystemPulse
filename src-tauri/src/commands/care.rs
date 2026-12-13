use crate::care_orchestrator::{
    apply_one_click_care, run_one_click_scan, OneClickFixReport, OneClickScanReport,
};
use crate::AppState;
use pulse_common::ScanProgressEvent;
use tauri::{Emitter, State};

#[tauri::command]
pub async fn cmd_run_one_click_scan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<OneClickScanReport, String> {
    let report = run_one_click_scan(&state.app_dir, |evt: ScanProgressEvent| {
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
    Ok(apply_one_click_care(
        clean_category_ids,
        enable_safe_tweaks,
        create_restore_point,
        &state.app_dir,
    )
    .await)
}
