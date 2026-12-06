pub mod analyzer;
pub mod game_watcher;
pub mod governor;
pub mod gpu;
pub mod models;
pub mod network;
pub mod topology;
pub mod whitelist;

use analyzer::{ImpactAnalyzer, SessionAccumulator};
use chrono::Utc;
use models::{
    ActiveGameInfo, CpuTopologyInfo, DashboardSnapshot, GameModeState, GpuTelemetry, ProcessMetric,
};
use network::NetworkMonitor;
use pulse_common::{is_elevated, is_run_at_startup_enabled};
use pulse_safety::snapshot::{AppConfig, SnapshotManager, TurboProfile};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub struct GameBoostDaemon {
    pub mode: GameModeState,
    pub active_game: Option<ActiveGameInfo>,
    pub game_started_instant: Option<Instant>,
    pub manual_override: Option<String>,
    pub topology: CpuTopologyInfo,
    pub gpu: GpuTelemetry,
    pub analyzer: ImpactAnalyzer,
    pub snapshot: SnapshotManager,
    pub config: AppConfig,
    pub network: NetworkMonitor,
    pub session: Option<SessionAccumulator>,
    pub contained_pids: HashSet<u32>,
    pub trimmed_pids: HashSet<u32>,
    pub last_trim_at: Option<Instant>,
    pub last_metrics: Vec<ProcessMetric>,
    pub cpu_total_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_used_pct: f32,
    pub last_status_message: Option<String>,
}

impl Default for GameBoostDaemon {
    fn default() -> Self {
        Self::new()
    }
}

impl GameBoostDaemon {
    pub fn new() -> Self {
        let topo = topology::detect_cpu_topology();
        let mut snapshot = SnapshotManager::new_at(SnapshotManager::default_app_dir());
        let mut config = snapshot.load_config();
        config.run_at_startup = is_run_at_startup_enabled();

        if snapshot.has_pending_os_changes() {
            recover_dirty_snapshot(&mut snapshot);
        }

        let mut net = NetworkMonitor::new();
        let (_, dns_servers) = network::read_active_dns_servers();
        net.active_dns = dns_servers;
        net.mmcss_active = network::is_mmcss_unthrottled();

        let analyzer = ImpactAnalyzer::new(topo.total_logical);
        let (initial_gpu, _) = gpu::query_gpu_snapshot();

        Self {
            mode: GameModeState::Idle,
            active_game: None,
            game_started_instant: None,
            manual_override: None,
            topology: topo,
            gpu: initial_gpu,
            analyzer,
            snapshot,
            config,
            network: net,
            session: None,
            contained_pids: HashSet::new(),
            trimmed_pids: HashSet::new(),
            last_trim_at: None,
            last_metrics: Vec::new(),
            cpu_total_pct: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_used_pct: 0.0,
            last_status_message: None,
        }
    }
}

pub fn recover_dirty_snapshot(snapshot: &mut SnapshotManager) {
    governor::restore_power_plan(snapshot);
    network::remove_game_qos(snapshot);
    network::restore_update_services(snapshot);
    network::restore_mmcss_tuning(snapshot);
    network::restore_dns(snapshot);
    network::restore_wifi_scan(snapshot);
    gpu::restore_gpu_preferences(snapshot);
    snapshot.clear_all();
}

pub fn build_dashboard_snapshot(d: &GameBoostDaemon) -> DashboardSnapshot {
    let mut active_game = d.active_game.clone();
    if let (Some(ref mut g), Some(started)) = (&mut active_game, d.game_started_instant) {
        g.elapsed_secs = started.elapsed().as_secs();
    }

    DashboardSnapshot {
        mode: d.mode.clone(),
        turbo_profile: d.config.turbo_profile.clone(),
        active_game,
        is_elevated: is_elevated(),
        cpu_total_pct: d.cpu_total_pct,
        ram_used_gb: d.ram_used_gb,
        ram_total_gb: d.ram_total_gb,
        ram_used_pct: d.ram_used_pct,
        topology: d.topology.clone(),
        gpu: d.gpu.clone(),
        processes: d.last_metrics.iter().take(40).cloned().collect(),
        contained_count: d.contained_pids.len(),
        network: d.network.telemetry(),
        config: d.config.clone(),
        snapshot_state: d.snapshot.state.clone(),
        snapshot_path: d.snapshot.snapshot_path().to_string_lossy().to_string(),
        last_status_message: d.last_status_message.clone(),
    }
}

pub fn enter_gaming_mode(
    d: &mut GameBoostDaemon,
    pid: Option<u32>,
    exe_name: String,
    exe_path: Option<String>,
    manual_override: bool,
) {
    if d.mode == GameModeState::Gaming {
        return;
    }
    d.mode = GameModeState::Gaming;
    d.game_started_instant = Some(Instant::now());
    d.active_game = Some(ActiveGameInfo {
        pid,
        exe_name: exe_name.clone(),
        exe_path,
        manual_override,
        started_at: Utc::now().to_rfc3339(),
        elapsed_secs: 0,
    });
    d.session = Some(SessionAccumulator::start(exe_name.clone()));
    d.trimmed_pids.clear();
    d.last_trim_at = None;

    if d.config.auto_power_plan {
        let _ = governor::activate_high_performance_power_plan(&mut d.snapshot);
    }
    if d.config.auto_qos_dscp && is_elevated() {
        if network::apply_game_qos(&exe_name, &mut d.snapshot).is_ok() {
            d.network.qos_active = true;
        }
    }
    if d.config.auto_pause_updates && is_elevated() {
        if network::pause_update_services(&mut d.snapshot).is_ok() {
            d.network.updates_paused = true;
        }
    }
    if d.config.auto_mmcss && is_elevated() {
        if network::apply_mmcss_tuning(&mut d.snapshot).is_ok() {
            d.network.mmcss_active = true;
        }
    }
    if d.config.wifi_scan_suppression_opt_in && is_elevated() {
        if network::set_wifi_scan_suppression(true, &mut d.snapshot).is_ok() {
            d.network.wifi_scan_suppressed = true;
        }
    }

    d.last_status_message = Some(format!(
        "Modo Jogo ativo para '{exe_name}'. Monitorando e contendo vilões em background."
    ));
}

pub fn exit_gaming_mode(d: &mut GameBoostDaemon) {
    if d.mode == GameModeState::Idle && d.active_game.is_none() {
        return;
    }

    governor::restore_all_processes(&mut d.snapshot);
    governor::restore_power_plan(&mut d.snapshot);
    network::remove_game_qos(&mut d.snapshot);
    network::restore_update_services(&mut d.snapshot);
    network::restore_wifi_scan(&mut d.snapshot);

    d.contained_pids.clear();
    d.trimmed_pids.clear();
    d.network.qos_active = false;
    d.network.updates_paused = false;
    d.network.wifi_scan_suppressed = false;
    d.mode = GameModeState::Idle;
    d.active_game = None;
    d.game_started_instant = None;

    if let Some(acc) = d.session.take() {
        let report = acc.finalize();
        d.snapshot.append_history(report);
    }

    d.last_status_message = Some("Sessão encerrada. Prioridades, energia e rede restauradas.".into());
}

pub fn set_turbo_profile(d: &mut GameBoostDaemon, profile: TurboProfile) {
    if d.config.turbo_profile == profile {
        return;
    }
    if d.mode == GameModeState::Gaming && profile != TurboProfile::Gaming {
        d.manual_override = None;
        exit_gaming_mode(d);
    } else if d.mode == GameModeState::WorkFocus && profile != TurboProfile::WorkFocus {
        governor::restore_all_processes(&mut d.snapshot);
        d.contained_pids.clear();
        d.mode = GameModeState::Idle;
    }

    d.config.turbo_profile = profile.clone();
    d.snapshot.save_config(&d.config);

    match profile {
        TurboProfile::Gaming => {
            d.last_status_message = Some("Perfil Turbo: Modo Jogo (detecção automática ativa).".into());
        }
        TurboProfile::WorkFocus => {
            d.mode = GameModeState::WorkFocus;
            d.last_status_message = Some("Perfil Turbo: Modo Trabalho/Silencioso (contendo apenas atualizadores).".into());
        }
        TurboProfile::Passive => {
            d.mode = GameModeState::Idle;
            d.last_status_message = Some("Perfil Turbo: Passivo (apenas monitoramento leve).".into());
        }
    }
}

pub fn perform_full_rollback(d: &mut GameBoostDaemon) {
    exit_gaming_mode(d);
    network::restore_mmcss_tuning(&mut d.snapshot);
    network::restore_dns(&mut d.snapshot);
    gpu::restore_gpu_preferences(&mut d.snapshot);
    d.network.mmcss_active = false;
    let (_, dns_servers) = network::read_active_dns_servers();
    d.network.active_dns = dns_servers;
    d.snapshot.clear_all();
}

pub fn run_background_tick(
    d: &mut GameBoostDaemon,
    ping_ms: Option<f64>,
    gpu_tel: GpuTelemetry,
    gpu_procs: HashMap<u32, (f32, f64)>,
) {
    d.gpu = gpu_tel;
    d.network.push_probe(ping_ms);
    let net_tel = d.network.telemetry();

    let active_pid = d.active_game.as_ref().and_then(|g| g.pid);
    let fg_pid = game_watcher::get_foreground_pid();
    let self_pid = std::process::id();

    let sample = d.analyzer.sample(
        active_pid,
        fg_pid,
        self_pid,
        &d.config.user_whitelist,
        &d.config.custom_games,
        &d.contained_pids,
        &d.trimmed_pids,
        &gpu_procs,
    );

    d.cpu_total_pct = sample.cpu_total_pct;
    d.ram_used_gb = sample.ram_used_gb;
    d.ram_total_gb = sample.ram_total_gb;
    d.ram_used_pct = sample.ram_used_pct;

    match d.config.turbo_profile {
        TurboProfile::Passive => {
            if d.mode != GameModeState::Idle {
                exit_gaming_mode(d);
            }
        }
        TurboProfile::WorkFocus => {
            d.mode = GameModeState::WorkFocus;
            let bg_mask = d.topology.background_target_mask;
            for m in &sample.metrics {
                if whitelist::is_work_focus_target(&m.exe_name)
                    && !d.contained_pids.contains(&m.pid)
                    && !whitelist::is_protected_process(
                        &m.exe_name,
                        m.exe_path.as_deref(),
                        m.pid,
                        None,
                        fg_pid,
                        self_pid,
                        &d.config.user_whitelist,
                        &d.config.custom_games,
                    )
                    && (m.cpu_pct >= 2.0 || m.disk_kbps >= 256.0)
                {
                    if governor::contain_process(m.pid, &m.exe_name, bg_mask, &mut d.snapshot)
                        .is_ok()
                    {
                        d.contained_pids.insert(m.pid);
                    }
                }
            }
        }
        TurboProfile::Gaming => {
            let detected = game_watcher::detect_active_game(
                &sample.raw_processes,
                &d.config.custom_games,
                d.manual_override.as_deref(),
                self_pid,
                &d.config.user_whitelist,
            );

            match (d.mode.clone(), detected) {
                (GameModeState::Idle | GameModeState::WorkFocus, Some((pid, exe, path, manual))) => {
                    d.mode = GameModeState::Idle;
                    enter_gaming_mode(d, pid, exe, path, manual);
                }
                (GameModeState::Gaming, None) => {
                    exit_gaming_mode(d);
                }
                (GameModeState::Gaming, Some((pid, exe, path, manual))) => {
                    if let Some(ref mut g) = d.active_game {
                        if g.pid != pid || g.exe_name != exe {
                            g.pid = pid;
                            g.exe_name = exe;
                            g.exe_path = path;
                            g.manual_override = manual;
                        }
                    }
                    if let Some(gpid) = pid {
                        if let Some(orig) = d.snapshot.state.throttled_processes.get(&gpid).cloned()
                        {
                            let _ = governor::restore_process(gpid, &orig);
                            d.snapshot.remove_process_record(gpid);
                            d.contained_pids.remove(&gpid);
                        }
                    }
                }
                _ => {}
            }

            if d.mode == GameModeState::Gaming {
                if d.config.auto_contain_enabled {
                    let cpu_thresh = d.config.cpu_threshold_pct;
                    let impact_thresh = d.config.impact_threshold;
                    let bg_mask = d.topology.background_target_mask;
                    let cur_game_pid = d.active_game.as_ref().and_then(|g| g.pid);

                    for m in &sample.metrics {
                        if whitelist::is_protected_process(
                            &m.exe_name,
                            m.exe_path.as_deref(),
                            m.pid,
                            cur_game_pid,
                            fg_pid,
                            self_pid,
                            &d.config.user_whitelist,
                            &d.config.custom_games,
                        ) {
                            continue;
                        }
                        if !d.contained_pids.contains(&m.pid)
                            && (m.cpu_pct >= cpu_thresh || m.impact_score >= impact_thresh)
                        {
                            if governor::contain_process(m.pid, &m.exe_name, bg_mask, &mut d.snapshot)
                                .is_ok()
                            {
                                d.contained_pids.insert(m.pid);
                                if let Some(ref mut sess) = d.session {
                                    sess.total_contained_actions += 1;
                                }
                            }
                        }
                    }
                }

                if d.config.smart_ram_trim {
                    let ram_load = governor::global_ram_load_pct() as f32;
                    let cooldown_ok = d
                        .last_trim_at
                        .map(|t| t.elapsed() >= Duration::from_secs(90))
                        .unwrap_or(true);
                    let is_initial = d.last_trim_at.is_none();

                    if cooldown_ok && (is_initial || ram_load >= d.config.ram_trim_threshold_pct) {
                        let cur_game_pid = d.active_game.as_ref().and_then(|g| g.pid);
                        for m in &sample.metrics {
                            if m.memory_mb > 150.0
                                && m.cpu_pct < 2.0
                                && !whitelist::is_protected_process(
                                    &m.exe_name,
                                    m.exe_path.as_deref(),
                                    m.pid,
                                    cur_game_pid,
                                    fg_pid,
                                    self_pid,
                                    &d.config.user_whitelist,
                                    &d.config.custom_games,
                                )
                            {
                                if governor::smart_trim_process_ram(m.pid) {
                                    d.trimmed_pids.insert(m.pid);
                                }
                            }
                        }
                        d.last_trim_at = Some(Instant::now());
                    }
                }

                if let Some(ref mut sess) = d.session {
                    sess.record_tick(
                        d.ram_used_pct,
                        net_tel.current_ping_ms,
                        net_tel.jitter_ms,
                        &sample.metrics,
                    );
                }
            }
        }
    }

    d.last_metrics = sample.metrics;
}
