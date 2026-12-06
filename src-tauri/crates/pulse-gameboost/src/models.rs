use pulse_safety::snapshot::{AppConfig, SnapshotState, TurboProfile};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameModeState {
    Idle,
    Gaming,
    WorkFocus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContainmentStatus {
    Protected,
    Normal,
    Contained,
    RamTrimmed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveGameInfo {
    pub pid: Option<u32>,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub manual_override: bool,
    pub started_at: String,
    pub elapsed_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuTopologyInfo {
    pub total_logical: usize,
    pub is_hybrid: bool,
    pub full_mask: usize,
    pub background_target_mask: usize,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuTelemetry {
    pub available: bool,
    pub name: String,
    pub utilization_pct: f32,
    pub temperature_c: f32,
    pub vram_used_mb: f64,
    pub vram_total_mb: f64,
    pub vram_used_pct: f32,
    pub power_watts: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub hags_enabled: bool,
    pub game_mode_enabled: bool,
    pub gpu_hogs_count: usize,
}

impl Default for GpuTelemetry {
    fn default() -> Self {
        Self {
            available: false,
            name: "GPU não detectada".to_string(),
            utilization_pct: 0.0,
            temperature_c: 0.0,
            vram_used_mb: 0.0,
            vram_total_mb: 0.0,
            vram_used_pct: 0.0,
            power_watts: None,
            clock_mhz: None,
            hags_enabled: false,
            game_mode_enabled: true,
            gpu_hogs_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessMetric {
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: Option<String>,
    pub cpu_pct: f32,
    pub memory_mb: f64,
    pub disk_kbps: f64,
    pub net_endpoints: u32,
    #[serde(default)]
    pub gpu_pct: f32,
    #[serde(default)]
    pub vram_mb: f64,
    pub impact_score: f32,
    pub containment: ContainmentStatus,
    pub containment_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingSample {
    pub timestamp: String,
    pub ping_ms: Option<f64>,
    pub jitter_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkTelemetry {
    pub current_ping_ms: Option<f64>,
    pub avg_ping_ms: Option<f64>,
    pub jitter_ms: f64,
    pub packet_loss_pct: f32,
    pub samples: Vec<PingSample>,
    pub qos_active: bool,
    pub updates_paused: bool,
    pub mmcss_active: bool,
    pub wifi_scan_suppressed: bool,
    pub active_dns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBenchmarkResult {
    pub provider: String,
    pub primary: String,
    pub secondary: String,
    pub avg_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSnapshot {
    pub mode: GameModeState,
    pub turbo_profile: TurboProfile,
    pub active_game: Option<ActiveGameInfo>,
    pub is_elevated: bool,
    pub cpu_total_pct: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_used_pct: f32,
    pub topology: CpuTopologyInfo,
    pub gpu: GpuTelemetry,
    pub processes: Vec<ProcessMetric>,
    pub contained_count: usize,
    pub network: NetworkTelemetry,
    pub config: AppConfig,
    pub snapshot_state: SnapshotState,
    pub snapshot_path: String,
    pub last_status_message: Option<String>,
}
