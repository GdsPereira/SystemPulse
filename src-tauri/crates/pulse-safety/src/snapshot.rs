use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TurboProfile {
    Gaming,
    WorkFocus,
    Passive,
}

impl Default for TurboProfile {
    fn default() -> Self {
        Self::Gaming
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub auto_contain_enabled: bool,
    pub auto_power_plan: bool,
    pub smart_ram_trim: bool,
    pub auto_qos_dscp: bool,
    pub auto_pause_updates: bool,
    pub auto_mmcss: bool,
    pub wifi_scan_suppression_opt_in: bool,
    pub cpu_threshold_pct: f32,
    pub ram_trim_threshold_pct: f32,
    pub impact_threshold: f32,
    pub run_at_startup: bool,
    pub user_whitelist: Vec<String>,
    pub custom_games: Vec<String>,
    #[serde(default)]
    pub turbo_profile: TurboProfile,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            auto_contain_enabled: true,
            auto_power_plan: true,
            smart_ram_trim: true,
            auto_qos_dscp: true,
            auto_pause_updates: true,
            auto_mmcss: false,
            wifi_scan_suppression_opt_in: false,
            cpu_threshold_pct: 5.0,
            ram_trim_threshold_pct: 78.0,
            impact_threshold: 18.0,
            run_at_startup: false,
            user_whitelist: vec![
                "discord.exe".to_string(),
                "obs64.exe".to_string(),
                "teamspeak3.exe".to_string(),
                "steam.exe".to_string(),
            ],
            custom_games: Vec::new(),
            turbo_profile: TurboProfile::Gaming,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VillainSummary {
    pub exe_name: String,
    pub peak_cpu_pct: f32,
    pub avg_cpu_pct: f32,
    pub peak_memory_mb: f64,
    pub peak_disk_kbps: f64,
    pub peak_net_endpoints: u32,
    pub max_impact_score: f32,
    pub was_contained: bool,
    pub samples_flagged: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionReport {
    pub id: String,
    pub game_name: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_secs: u64,
    pub peak_ram_pct: f32,
    pub avg_ping_ms: Option<f64>,
    pub avg_jitter_ms: f64,
    pub total_contained_actions: u32,
    pub top_villains: Vec<VillainSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OriginalProcessState {
    pub pid: u32,
    pub exe_name: String,
    pub original_priority: u32,
    pub original_affinity: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MmcssBackup {
    pub network_throttling_index: Option<u32>,
    pub system_responsiveness: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DnsBackup {
    pub interface_alias: String,
    pub was_dhcp: bool,
    pub servers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SnapshotState {
    pub throttled_processes: HashMap<u32, OriginalProcessState>,
    pub original_power_plan_guid: Option<String>,
    pub active_qos_policy_name: Option<String>,
    pub paused_services: Vec<String>,
    pub original_mmcss: Option<MmcssBackup>,
    pub original_dns: Option<DnsBackup>,
    pub wifi_autoconfig_disabled_iface: Option<String>,
    #[serde(default)]
    pub original_gpu_preferences: HashMap<String, Option<String>>,
}

pub struct SnapshotManager {
    base_dir: PathBuf,
    snapshot_file: PathBuf,
    config_file: PathBuf,
    history_file: PathBuf,
    pub state: SnapshotState,
}

impl SnapshotManager {
    pub fn default_app_dir() -> PathBuf {
        pulse_common::default_app_data_dir()
    }

    pub fn new_at(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);
        let snapshot_file = base_dir.join("snapshot.json");
        let config_file = base_dir.join("config.json");
        let history_file = base_dir.join("history.json");

        let state = if snapshot_file.exists() {
            fs::read_to_string(&snapshot_file)
                .ok()
                .and_then(|s| serde_json::from_str::<SnapshotState>(&s).ok())
                .unwrap_or_default()
        } else {
            SnapshotState::default()
        };

        Self {
            base_dir,
            snapshot_file,
            config_file,
            history_file,
            state,
        }
    }

    pub fn snapshot_path(&self) -> &Path {
        &self.snapshot_file
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn persist(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let tmp = self.snapshot_file.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.snapshot_file);
            }
        }
    }

    pub fn record_process_original(
        &mut self,
        pid: u32,
        exe_name: String,
        original_priority: u32,
        original_affinity: usize,
    ) {
        if !self.state.throttled_processes.contains_key(&pid) {
            self.state.throttled_processes.insert(
                pid,
                OriginalProcessState {
                    pid,
                    exe_name,
                    original_priority,
                    original_affinity,
                },
            );
            self.persist();
        }
    }

    pub fn remove_process_record(&mut self, pid: u32) {
        if self.state.throttled_processes.remove(&pid).is_some() {
            self.persist();
        }
    }

    pub fn record_power_plan_if_unset(&mut self, guid: String) {
        if self.state.original_power_plan_guid.is_none() {
            self.state.original_power_plan_guid = Some(guid);
            self.persist();
        }
    }

    pub fn clear_power_plan(&mut self) {
        if self.state.original_power_plan_guid.take().is_some() {
            self.persist();
        }
    }

    pub fn record_qos_policy(&mut self, policy_name: String) {
        self.state.active_qos_policy_name = Some(policy_name);
        self.persist();
    }

    pub fn clear_qos_policy(&mut self) {
        if self.state.active_qos_policy_name.take().is_some() {
            self.persist();
        }
    }

    pub fn record_paused_service(&mut self, service_name: String) {
        if !self
            .state
            .paused_services
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&service_name))
        {
            self.state.paused_services.push(service_name);
            self.persist();
        }
    }

    pub fn clear_paused_services(&mut self) {
        if !self.state.paused_services.is_empty() {
            self.state.paused_services.clear();
            self.persist();
        }
    }

    pub fn record_mmcss_if_unset(&mut self, backup: MmcssBackup) {
        if self.state.original_mmcss.is_none() {
            self.state.original_mmcss = Some(backup);
            self.persist();
        }
    }

    pub fn clear_mmcss(&mut self) {
        if self.state.original_mmcss.take().is_some() {
            self.persist();
        }
    }

    pub fn record_dns_if_unset(&mut self, backup: DnsBackup) {
        if self.state.original_dns.is_none() {
            self.state.original_dns = Some(backup);
            self.persist();
        }
    }

    pub fn clear_dns(&mut self) {
        if self.state.original_dns.take().is_some() {
            self.persist();
        }
    }

    pub fn record_wifi_autoconfig(&mut self, iface: String) {
        if self.state.wifi_autoconfig_disabled_iface.is_none() {
            self.state.wifi_autoconfig_disabled_iface = Some(iface);
            self.persist();
        }
    }

    pub fn clear_wifi_autoconfig(&mut self) {
        if self.state.wifi_autoconfig_disabled_iface.take().is_some() {
            self.persist();
        }
    }

    pub fn record_gpu_preference_if_unset(&mut self, exe_path: String, previous: Option<String>) {
        if !self.state.original_gpu_preferences.contains_key(&exe_path) {
            self.state
                .original_gpu_preferences
                .insert(exe_path, previous);
            self.persist();
        }
    }

    pub fn clear_gpu_preferences(&mut self) {
        if !self.state.original_gpu_preferences.is_empty() {
            self.state.original_gpu_preferences.clear();
            self.persist();
        }
    }

    pub fn has_pending_os_changes(&self) -> bool {
        self.state.original_power_plan_guid.is_some()
            || self.state.active_qos_policy_name.is_some()
            || !self.state.paused_services.is_empty()
            || self.state.original_mmcss.is_some()
            || self.state.original_dns.is_some()
            || self.state.wifi_autoconfig_disabled_iface.is_some()
            || !self.state.original_gpu_preferences.is_empty()
    }

    pub fn clear_all(&mut self) {
        self.state = SnapshotState::default();
        self.persist();
    }

    pub fn load_config(&self) -> AppConfig {
        if self.config_file.exists() {
            if let Ok(raw) = fs::read_to_string(&self.config_file) {
                if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    return cfg;
                }
            }
        }
        let default_cfg = AppConfig::default();
        self.save_config(&default_cfg);
        default_cfg
    }

    pub fn save_config(&self, cfg: &AppConfig) {
        if let Ok(json) = serde_json::to_string_pretty(cfg) {
            let _ = fs::write(&self.config_file, json);
        }
    }

    pub fn load_history(&self) -> Vec<SessionReport> {
        if self.history_file.exists() {
            if let Ok(raw) = fs::read_to_string(&self.history_file) {
                if let Ok(list) = serde_json::from_str::<Vec<SessionReport>>(&raw) {
                    return list;
                }
            }
        }
        Vec::new()
    }

    pub fn append_history(&self, report: SessionReport) {
        let mut history = self.load_history();
        history.insert(0, report);
        history.truncate(25);
        if let Ok(json) = serde_json::to_string_pretty(&history) {
            let _ = fs::write(&self.history_file, json);
        }
    }

    pub fn clear_history(&self) {
        let _ = fs::write(&self.history_file, "[]");
    }
}
