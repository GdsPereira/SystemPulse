use crate::{
    open_or_focus_main_window, read_cached_snapshot, refresh_cached_snapshot, AppState, SHOULD_EXIT,
};
use pulse_common::{is_elevated, relaunch_as_admin};
use pulse_gameboost::models::{DashboardSnapshot, DnsBenchmarkResult};
use pulse_gameboost::{
    build_dashboard_snapshot, enter_gaming_mode, exit_gaming_mode, game_watcher, governor, gpu,
    network, perform_full_rollback, set_logon_autostart, set_turbo_profile, whitelist,
};
use pulse_safety::snapshot::{AppConfig, SessionReport, SnapshotManager, TurboProfile};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::State;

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
pub fn get_dashboard_snapshot(state: State<'_, AppState>) -> Result<DashboardSnapshot, String> {
    read_cached_snapshot(&state.cached_snapshot)
}

#[tauri::command]
pub async fn set_turbo_profile_cmd(
    profile: TurboProfile,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        set_turbo_profile(&mut guard, profile);
        refresh_cached_snapshot(&cache, &guard);
        Ok(build_dashboard_snapshot(&guard))
    })
    .await
    .map_err(|e| format!("Erro ao alterar perfil Turbo: {e}"))?
}

#[tauri::command]
pub async fn toggle_manual_game_mode(
    active: bool,
    target_name: Option<String>,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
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
        refresh_cached_snapshot(&cache, &guard);
        Ok(build_dashboard_snapshot(&guard))
    })
    .await
    .map_err(|e| format!("Erro ao alternar Modo Jogo: {e}"))?
}

#[tauri::command]
pub async fn contain_process_now(pid: u32, state: State<'_, AppState>) -> Result<String, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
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
        refresh_cached_snapshot(&cache, &guard);
        Ok(guard.last_status_message.clone().unwrap_or_default())
    })
    .await
    .map_err(|e| format!("Erro ao conter processo: {e}"))?
}

#[tauri::command]
pub async fn restore_process_now(pid: u32, state: State<'_, AppState>) -> Result<String, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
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
        refresh_cached_snapshot(&cache, &guard);
        Ok(msg)
    })
    .await
    .map_err(|e| format!("Erro ao restaurar processo: {e}"))?
}

#[tauri::command]
pub async fn update_whitelist(
    entries: Vec<String>,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.config.user_whitelist = entries
            .into_iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        guard.snapshot.save_config(&guard.config);
        refresh_cached_snapshot(&cache, &guard);
        Ok(guard.config.clone())
    })
    .await
    .map_err(|e| format!("Erro ao atualizar whitelist: {e}"))?
}

#[tauri::command]
pub async fn add_custom_game(
    exe_name: String,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let clean = exe_name.trim().to_ascii_lowercase();
    if clean.is_empty() || !clean.ends_with(".exe") {
        return Err("Informe o nome completo do executável (ex: meujogo.exe).".into());
    }
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        if !guard.config.custom_games.iter().any(|g| g == &clean) {
            guard.config.custom_games.push(clean);
            guard.snapshot.save_config(&guard.config);
        }
        refresh_cached_snapshot(&cache, &guard);
        Ok(guard.config.clone())
    })
    .await
    .map_err(|e| format!("Erro ao adicionar jogo personalizado: {e}"))?
}

#[tauri::command]
pub async fn remove_custom_game(
    exe_name: String,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard
            .config
            .custom_games
            .retain(|g| !g.eq_ignore_ascii_case(&exe_name));
        guard.snapshot.save_config(&guard.config);
        refresh_cached_snapshot(&cache, &guard);
        Ok(guard.config.clone())
    })
    .await
    .map_err(|e| format!("Erro ao remover jogo personalizado: {e}"))?
}

#[tauri::command]
pub async fn update_config(
    config: AppConfig,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    let prev_startup = state
        .cached_snapshot
        .read()
        .map(|g| g.snapshot.config.run_at_startup)
        .unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        // Run Task Scheduler / Registry autostart update OUTSIDE the daemon mutex.
        if config.run_at_startup != prev_startup {
            set_logon_autostart(config.run_at_startup)?;
        }
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.config = config;
        guard.snapshot.save_config(&guard.config);
        refresh_cached_snapshot(&cache, &guard);
        Ok(guard.config.clone())
    })
    .await
    .map_err(|e| format!("Erro ao salvar configurações: {e}"))?
}

#[tauri::command]
pub async fn run_dns_benchmark() -> Result<Vec<DnsBenchmarkResult>, String> {
    Ok(network::benchmark_dns_providers().await)
}

#[tauri::command]
pub async fn apply_dns(
    primary: String,
    secondary: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        network::apply_dns_provider(&primary, &secondary, &mut guard.snapshot)?;
        let (_, servers) = network::read_active_dns_servers();
        guard.network.active_dns = servers;
        let msg = format!("DNS alterado para {primary} / {secondary}.");
        guard.last_status_message = Some(msg.clone());
        refresh_cached_snapshot(&cache, &guard);
        Ok(msg)
    })
    .await
    .map_err(|e| format!("Erro ao aplicar DNS: {e}"))?
}

#[tauri::command]
pub async fn reset_dns(state: State<'_, AppState>) -> Result<String, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        network::restore_dns(&mut guard.snapshot);
        let (_, servers) = network::read_active_dns_servers();
        guard.network.active_dns = servers;
        let msg = "DNS restaurado para o padrão original / DHCP.".to_string();
        guard.last_status_message = Some(msg.clone());
        refresh_cached_snapshot(&cache, &guard);
        Ok(msg)
    })
    .await
    .map_err(|e| format!("Erro ao restaurar DNS: {e}"))?
}

#[tauri::command]
pub async fn set_network_feature(
    feature: String,
    enable: bool,
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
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
        refresh_cached_snapshot(&cache, &guard);
        Ok(build_dashboard_snapshot(&guard))
    })
    .await
    .map_err(|e| format!("Erro ao configurar recurso de rede: {e}"))?
}

#[tauri::command]
pub async fn get_session_history(state: State<'_, AppState>) -> Result<Vec<SessionReport>, String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || SnapshotManager::new_at(app_dir).load_history())
        .await
        .map_err(|e| format!("Erro ao ler histórico de sessões: {e}"))
}

#[tauri::command]
pub async fn clear_session_history(state: State<'_, AppState>) -> Result<(), String> {
    let app_dir = state.app_dir.clone();
    tokio::task::spawn_blocking(move || SnapshotManager::new_at(app_dir).clear_history())
        .await
        .map_err(|e| format!("Erro ao limpar histórico de sessões: {e}"))
}

#[tauri::command]
pub async fn trigger_full_rollback(
    state: State<'_, AppState>,
) -> Result<DashboardSnapshot, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        guard.manual_override = None;
        perform_full_rollback(&mut guard);
        guard.last_status_message =
            Some("Rollback completo executado. Configurações do Windows restauradas.".into());
        refresh_cached_snapshot(&cache, &guard);
        Ok(build_dashboard_snapshot(&guard))
    })
    .await
    .map_err(|e| format!("Erro ao executar rollback completo: {e}"))?
}

#[tauri::command]
pub async fn set_gpu_preference(
    exe_path: String,
    preference: u32,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let daemon = Arc::clone(&state.daemon);
    let cache = Arc::clone(&state.cached_snapshot);
    tokio::task::spawn_blocking(move || {
        let mut guard = daemon
            .lock()
            .map_err(|_| "Estado bloqueado.".to_string())?;
        let msg = gpu::set_app_gpu_preference(&exe_path, preference, &mut guard.snapshot)?;
        guard.last_status_message = Some(msg.clone());
        refresh_cached_snapshot(&cache, &guard);
        Ok(msg)
    })
    .await
    .map_err(|e| format!("Erro ao definir preferência de GPU: {e}"))?
}

#[tauri::command]
pub async fn elevate_to_admin(
    active_page: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if is_elevated() {
        return Ok(());
    }
    let daemon = Arc::clone(&state.daemon);
    tokio::task::spawn_blocking(move || {
        relaunch_as_admin(active_page.as_deref())?;
        if let Ok(mut guard) = daemon.lock() {
            if guard.mode != pulse_gameboost::models::GameModeState::Idle
                || guard.snapshot.has_pending_os_changes()
            {
                guard.manual_override = None;
                perform_full_rollback(&mut guard);
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Erro ao solicitar elevação UAC: {e}"))??;

    SHOULD_EXIT.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn open_main_window_cmd(app: tauri::AppHandle) {
    open_or_focus_main_window(&app);
}
