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
    #[serde(default)]
    pub creation_time: Option<u64>,
    #[serde(default)]
    pub exe_path: Option<String>,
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

fn write_file_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, content)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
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
            let _ = write_file_atomic(&self.snapshot_file, json.as_bytes());
        }
    }

    pub fn record_process_original(
        &mut self,
        pid: u32,
        exe_name: String,
        original_priority: u32,
        original_affinity: usize,
    ) {
        self.record_process_original_with_identity(
            pid,
            exe_name,
            None,
            None,
            original_priority,
            original_affinity,
        );
    }

    pub fn record_process_original_with_identity(
        &mut self,
        pid: u32,
        exe_name: String,
        exe_path: Option<String>,
        creation_time: Option<u64>,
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
                    creation_time,
                    exe_path,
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
            let _ = write_file_atomic(&self.config_file, json.as_bytes());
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
            let _ = write_file_atomic(&self.history_file, json.as_bytes());
        }
    }

    pub fn clear_history(&self) {
        let _ = write_file_atomic(&self.history_file, b"[]");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "systempulse-snapshot-{tag}-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_report(id: &str) -> SessionReport {
        SessionReport {
            id: id.to_string(),
            game_name: "game.exe".to_string(),
            started_at: "2026-01-01T00:00:00Z".to_string(),
            ended_at: "2026-01-01T00:30:00Z".to_string(),
            duration_secs: 1800,
            peak_ram_pct: 65.0,
            avg_ping_ms: Some(18.5),
            avg_jitter_ms: 1.2,
            total_contained_actions: 2,
            top_villains: Vec::new(),
        }
    }

    #[test]
    fn save_config_writes_atomically_without_leaving_tmp_file() {
        let dir = temp_test_dir("config");
        let mgr = SnapshotManager::new_at(dir.clone());

        let mut cfg = AppConfig::default();
        cfg.cpu_threshold_pct = 12.5;
        cfg.turbo_profile = TurboProfile::WorkFocus;
        mgr.save_config(&cfg);

        assert!(dir.join("config.json").exists());
        assert!(!dir.join("config.json.tmp").exists());

        let loaded = mgr.load_config();
        assert!((loaded.cpu_threshold_pct - 12.5).abs() < f32::EPSILON);
        assert_eq!(loaded.turbo_profile, TurboProfile::WorkFocus);

        // Overwrite existing config atomically
        cfg.cpu_threshold_pct = 20.0;
        mgr.save_config(&cfg);
        assert!(!dir.join("config.json.tmp").exists());
        assert!((mgr.load_config().cpu_threshold_pct - 20.0).abs() < f32::EPSILON);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_and_clear_history_write_atomically_and_cap_at_25() {
        let dir = temp_test_dir("history");
        let mgr = SnapshotManager::new_at(dir.clone());

        for i in 0..30 {
            mgr.append_history(sample_report(&format!("sess-{i}")));
            assert!(!dir.join("history.json.tmp").exists());
        }

        let history = mgr.load_history();
        assert_eq!(history.len(), 25);
        assert_eq!(history[0].id, "sess-29");
        assert_eq!(history[24].id, "sess-5");

        mgr.clear_history();
        assert!(!dir.join("history.json.tmp").exists());
        assert!(mgr.load_history().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn process_identity_persists_and_deserializes_legacy_snapshots() {
        let dir = temp_test_dir("proc-identity");
        {
            let mut mgr = SnapshotManager::new_at(dir.clone());
            mgr.record_process_original_with_identity(
                4242,
                "updater.exe".to_string(),
                Some(r"C:\Program Files\App\updater.exe".to_string()),
                Some(133_500_000_000_000_000),
                0x20,
                0x0F,
            );
            assert!(!dir.join("snapshot.json.tmp").exists());
        }

        let reloaded = SnapshotManager::new_at(dir.clone());
        let entry = reloaded.state.throttled_processes.get(&4242).unwrap();
        assert_eq!(entry.creation_time, Some(133_500_000_000_000_000));
        assert_eq!(
            entry.exe_path.as_deref(),
            Some(r"C:\Program Files\App\updater.exe")
        );

        // Legacy JSON without creation_time / exe_path still deserializes cleanly
        let legacy_json = r#"{
            "pid": 1234,
            "exe_name": "old.exe",
            "original_priority": 32,
            "original_affinity": 15
        }"#;
        let legacy: OriginalProcessState = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy.pid, 1234);
        assert_eq!(legacy.creation_time, None);
        assert_eq!(legacy.exe_path, None);

        let _ = fs::remove_dir_all(&dir);
    }
}
