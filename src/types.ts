export type NavPage =
  | "care"
  | "drivers"
  | "cleaner"
  | "tuner"
  | "gameboost"
  | "toolbox"
  | "security"
  | "software"
  | "diagnostics"
  | "updates"
  | "rescue";

export type TurboProfile = "gaming" | "work_focus" | "passive";
export type GameModeState = "idle" | "gaming" | "work_focus";
export type ContainmentStatus = "protected" | "normal" | "contained" | "ram_trimmed";

export interface HealthScoreBreakdown {
  total_score: number;
  drivers_score: number;
  cleaner_score: number;
  boot_perf_score: number;
  network_safety_score: number;
  grade_label: string;
  is_partial: boolean;
}

export interface CareActionSummary {
  id: string;
  category: string;
  title: string;
  detail: string;
  auto_fixable: boolean;
  requires_admin: boolean;
}

export type CleanRiskLevel = "safe" | "browser" | "optional_shader" | "registry_safe";

export interface CleanCategoryItem {
  id: string;
  name: string;
  description: string;
  risk_level: CleanRiskLevel;
  bytes: number;
  item_count: number;
  requires_admin: boolean;
  browser_running: boolean;
  selected_by_default: boolean;
  paths: string[];
}

export interface SafeRegistryFinding {
  id: string;
  rule: string;
  hive: string;
  subkey: string;
  value_name: string | null;
  target_path: string;
  display_label: string;
  requires_admin: boolean;
}

export interface CleanPreview {
  categories: CleanCategoryItem[];
  registry_findings: SafeRegistryFinding[];
  total_reclaimable_bytes: number;
  total_files: number;
  total_registry_issues: number;
}

export interface CleanReport {
  bytes_freed: number;
  files_deleted: number;
  files_skipped_locked: number;
  registry_removed: number;
  registry_skipped: number;
  reg_backup_id: string | null;
  messages: string[];
}

export type DeviceCategory =
  "gpu" | "network" | "audio" | "storage_chipset" | "usb_peripheral" | "other";

export type DriverStatus = "healthy" | "problem" | "generic_inbox" | "update_available";

export interface PnpDeviceInfo {
  id: string;
  name: string;
  manufacturer: string;
  class_name: string;
  category: DeviceCategory;
  hardware_ids: string[];
  compatible_ids: string[];
  driver_version: string;
  driver_date: string;
  provider_name: string;
  inf_name: string;
  is_oem_inf: boolean;
  problem_code: number | null;
  status: DriverStatus;
}

export interface GpuDriverSummary {
  adapter_name: string;
  vendor: string;
  driver_version: string;
  driver_date: string;
  inf_name: string;
  official_portal_url: string;
}

export interface RuntimeItem {
  id: string;
  name: string;
  winget_id: string;
  installed: boolean;
  version: string | null;
  description: string;
}

export interface WuaDriverUpdate {
  update_id: string;
  title: string;
  driver_class: string;
  driver_manufacturer: string;
  driver_provider: string;
  driver_model: string;
  driver_hardware_id: string;
  driver_ver_date: string;
  max_download_bytes: number;
  matched_device_name: string | null;
  matched_inf_name: string | null;
  matched_device_driver_version: string | null;
  matched_device_driver_date: string | null;
  matched_hardware_id: string | null;
  match_kind: "hardware_id" | "compatible_id" | "unmatched";
}

export type WuaSearchOutcome =
  { status: "ok"; updates: WuaDriverUpdate[] } | { status: "unavailable"; reason: string };

export interface DriverSuiteSnapshot {
  devices: PnpDeviceInfo[];
  gpu_summaries: GpuDriverSummary[];
  runtimes: RuntimeItem[];
  wua: WuaSearchOutcome;
  total_devices: number;
  problem_devices_count: number;
  missing_runtimes_count: number;
}

export interface DriverInstallResult {
  restore_point_created: boolean;
  restore_point_message: string;
  backups_exported: number;
  installed_count: number;
  reboot_required: boolean;
  messages: string[];
}

export type HwidMatchRank =
  "no_match" | "compatible_id" | "vendor_device" | "subsys" | "exact_subsys_rev";

export type DriverCandidateVerdict = "upgrade" | "same" | "older" | "incompatible_arch";

export type DriverSourceTier =
  "windows_update" | "microsoft_catalog" | "oem_official" | "silicon_vendor";

export type InstallKind = "inf_cab" | "verified_installer" | "official_portal";

export type TrustStatus = "verified" | "untrusted" | "unsigned" | "error";

export interface TrustVerificationReport {
  status: TrustStatus;
  signer: string | null;
  win_status_code: number;
  detail: string;
}

export interface DriverCandidate {
  id: string;
  device_name: string;
  device_hwid: string;
  matched_hwid: string;
  match_rank: HwidMatchRank;
  source_tier: DriverSourceTier;
  source_label: string;
  installed_version: string;
  candidate_version: string;
  candidate_date: string;
  download_url: string;
  expected_sha256: string | null;
  size_bytes: number | null;
  changelog_url: string | null;
  install_kind: InstallKind;
  trust_status: TrustStatus;
  verdict: DriverCandidateVerdict;
}

export interface CatalogSearchReport {
  candidates: DriverCandidate[];
  sources_queried: string[];
  cache_hit: boolean;
  searched_at: string;
  warnings: string[];
}

export interface CandidateDownloadResult {
  candidate_id: string;
  file_path: string;
  size_bytes: number;
  sha256: string;
  trust_report: TrustVerificationReport;
}

export interface CandidateInstallResult {
  candidate_id: string;
  installed: boolean;
  reboot_required: boolean;
  restore_point_created: boolean;
  restore_point_message: string;
  backup_exported: boolean;
  backup_id: string | null;
  trust_report: TrustVerificationReport;
  staging_cleaned: boolean;
  exit_code: number | null;
  messages: string[];
}

export type StartupScope = "HkcuRun" | "HklmRun" | "HklmRunWow64" | "UserStartupFolder";

export type BootImpact = "low" | "medium" | "high";

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  scope: StartupScope;
  enabled: boolean;
  impact: BootImpact;
  requires_admin: boolean;
  is_microsoft: boolean;
}

export interface SystemTweakItem {
  id: string;
  category: string;
  title: string;
  description: string;
  enabled: boolean;
  requires_admin: boolean;
  requires_reboot: boolean;
  detail_badge: string | null;
}

export interface TunerOverview {
  startup_items: StartupItem[];
  tweaks: SystemTweakItem[];
  performance: PerformanceOverview;
}

export interface PerformanceOverview {
  total_memory_bytes: number;
  available_memory_bytes: number;
  wsl_installed: boolean;
  wsl_running_distros: string[];
}

export interface OneClickScanReport {
  score: HealthScoreBreakdown;
  cleaner_preview: CleanPreview;
  driver_snapshot: DriverSuiteSnapshot;
  tuner_overview: TunerOverview;
  active_dns: string[];
  ping_ms: number | null;
  free_c_pct: number | null;
  recommended_actions: CareActionSummary[];
  scan_issues: string[];
  scan_complete: boolean;
}

export interface OneClickFixReport {
  cleaner_report: CleanReport | null;
  tweaks_applied: string[];
  restore_point_message: string | null;
  new_scan: OneClickScanReport;
}

export type RepairToolId =
  | "sfc_scan"
  | "dism_check_health"
  | "dism_restore_health"
  | "network_reset"
  | "rebuild_icon_cache"
  | "chkdsk_scan"
  | "memory_diagnostic";

export interface RepairRunResult {
  tool: RepairToolId;
  success: boolean;
  reboot_recommended: boolean;
  summary: string;
}

export interface LargeFileEntry {
  path: string;
  name: string;
  parent_dir: string;
  size_bytes: number;
  extension: string;
}

export interface DiskAnalysisReport {
  root_path: string;
  files_scanned: number;
  total_large_bytes: number;
  cancelled: boolean;
  top_files: LargeFileEntry[];
}

export interface RestorePointEntry {
  sequence_number: number;
  description: string;
  creation_time: string;
  restore_point_type: string;
}

export interface DriverBackupManifest {
  id: string;
  device_name: string;
  hardware_id: string;
  inf_name: string;
  driver_version: string;
  driver_date: string;
  export_dir: string;
  exported_inf_path: string | null;
  created_at: string;
}

export interface RegistryBackupEntry {
  id: string;
  label: string;
  source_key: string;
  file_path: string;
  created_at: string;
  size_bytes: number;
}

export interface ChangeRecord {
  id: string;
  timestamp: string;
  action: string;
  summary: string;
  success: boolean;
  reversible: boolean;
  rollback_hint: string | null;
}

export interface ProtectionOverview {
  available: boolean;
  antivirus_enabled: boolean | null;
  realtime_enabled: boolean | null;
  signatures_updated: string | null;
  firewall_profiles_enabled: string[];
  warning: string | null;
}

export interface TcpConnectionItem {
  pid: number;
  process_name: string;
  local_address: string;
  local_port: number;
  remote_address: string;
  remote_port: number;
  state: string;
}

export interface UdpEndpointItem {
  pid: number;
  process_name: string;
  local_address: string;
  local_port: number;
}

export interface NetworkCommunications {
  tcp: TcpConnectionItem[];
  udp: UdpEndpointItem[];
}

export interface PhysicalDiskHealth {
  name: string;
  health: string | null;
  operational_status: string | null;
  media_type: string | null;
}

export interface SystemCrashEvent {
  occurred_at: string | null;
  event_id: number;
  source: string;
  summary: string;
}

export interface PrinterQueueItem {
  name: string;
  status: string;
  queued_jobs: number;
}

export interface SystemHealthOverview {
  system_volume_free_bytes: number | null;
  system_volume_total_bytes: number | null;
  pending_reboot: boolean | null;
  latest_hotfix_id: string | null;
  latest_hotfix_date: string | null;
  minidump_count: number | null;
  recent_crash_events: SystemCrashEvent[];
  disks: PhysicalDiskHealth[];
  warning: string | null;
}

export interface WindowsUpdateItem {
  update_id: string;
  title: string;
  kb_ids: string[];
  downloaded: boolean;
  mandatory: boolean;
  size_bytes: number;
}

export interface WindowsUpdateInstallResult {
  update_id: string;
  result_code: number;
  reboot_required: boolean;
  message: string;
}

export interface RescueOverview {
  app_data_dir: string;
  snapshot_path: string;
  has_pending_runtime_changes: boolean;
  snapshot_state: {
    throttled_processes: Record<string, { pid: number; exe_name: string }>;
    original_power_plan_guid: string | null;
    active_qos_policy_name: string | null;
    paused_services: string[];
    wifi_autoconfig_disabled_iface: string | null;
  };
  restore_points: RestorePointEntry[];
  driver_backups: DriverBackupManifest[];
  registry_backups: RegistryBackupEntry[];
}

export interface ActiveGameInfo {
  pid: number | null;
  exe_name: string;
  exe_path: string | null;
  manual_override: boolean;
  started_at: string;
  elapsed_secs: number;
}

export interface CpuTopologyInfo {
  total_logical: number;
  is_hybrid: boolean;
  full_mask: number;
  background_target_mask: number;
  summary: string;
}

export interface GpuTelemetry {
  available: boolean;
  name: string;
  utilization_pct: number;
  temperature_c: number;
  vram_used_mb: number;
  vram_total_mb: number;
  vram_used_pct: number;
  power_watts: number | null;
  clock_mhz: number | null;
  hags_enabled: boolean;
  game_mode_enabled: boolean;
  gpu_hogs_count: number;
}

export interface ProcessMetric {
  pid: number;
  exe_name: string;
  exe_path: string | null;
  cpu_pct: number;
  memory_mb: number;
  disk_kbps: number;
  net_endpoints: number;
  gpu_pct: number;
  vram_mb: number;
  impact_score: number;
  containment: ContainmentStatus;
  containment_detail: string | null;
}

export interface PingSample {
  timestamp: string;
  ping_ms: number | null;
  jitter_ms: number;
}

export interface NetworkTelemetry {
  current_ping_ms: number | null;
  avg_ping_ms: number | null;
  jitter_ms: number;
  packet_loss_pct: number;
  samples: PingSample[];
  qos_active: boolean;
  updates_paused: boolean;
  mmcss_active: boolean;
  wifi_scan_suppressed: boolean;
  active_dns: string[];
}

export interface DnsBenchmarkResult {
  provider: string;
  primary: string;
  secondary: string;
  avg_ms: number | null;
  min_ms: number | null;
  jitter_ms: number | null;
  loss_pct: number;
}

export interface AppConfig {
  auto_contain_enabled: boolean;
  auto_power_plan: boolean;
  smart_ram_trim: boolean;
  auto_qos_dscp: boolean;
  auto_pause_updates: boolean;
  auto_mmcss: boolean;
  wifi_scan_suppression_opt_in: boolean;
  cpu_threshold_pct: number;
  ram_trim_threshold_pct: number;
  impact_threshold: number;
  run_at_startup: boolean;
  user_whitelist: string[];
  custom_games: string[];
  turbo_profile: TurboProfile;
}

export interface VillainSummary {
  exe_name: string;
  peak_cpu_pct: number;
  avg_cpu_pct: number;
  peak_memory_mb: number;
  peak_disk_kbps: number;
  peak_net_endpoints: number;
  max_impact_score: number;
  was_contained: boolean;
  samples_flagged: number;
}

export interface SessionReport {
  id: string;
  game_name: string;
  started_at: string;
  ended_at: string;
  duration_secs: number;
  peak_ram_pct: number;
  avg_ping_ms: number | null;
  avg_jitter_ms: number;
  total_contained_actions: number;
  top_villains: VillainSummary[];
}

export interface DashboardSnapshot {
  mode: GameModeState;
  turbo_profile: TurboProfile;
  active_game: ActiveGameInfo | null;
  is_elevated: boolean;
  cpu_total_pct: number;
  ram_used_gb: number;
  ram_total_gb: number;
  ram_used_pct: number;
  topology: CpuTopologyInfo;
  gpu: GpuTelemetry;
  processes: ProcessMetric[];
  contained_count: number;
  network: NetworkTelemetry;
  config: AppConfig;
  snapshot_path: string;
  last_status_message: string | null;
}
