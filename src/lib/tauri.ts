import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  CleanPreview,
  CleanReport,
  ChangeRecord,
  DashboardSnapshot,
  DiskAnalysisReport,
  DnsBenchmarkResult,
  DriverBackupManifest,
  DriverInstallResult,
  DriverSuiteSnapshot,
  OneClickFixReport,
  OneClickScanReport,
  ProtectionOverview,
  NetworkCommunications,
  PerformanceOverview,
  PrinterQueueItem,
  SystemHealthOverview,
  WindowsUpdateItem,
  WindowsUpdateInstallResult,
  RepairRunResult,
  RepairToolId,
  RescueOverview,
  SessionReport,
  StartupScope,
  TunerOverview,
  TurboProfile,
} from "../types";

export const api = {
  // 1-Click Care
  runOneClickScan: () => invoke<OneClickScanReport>("cmd_run_one_click_scan"),
  applyOneClickCare: (
    cleanCategoryIds: string[],
    enableSafeTweaks: boolean,
    createRestorePoint: boolean
  ) =>
    invoke<OneClickFixReport>("cmd_apply_one_click_care", {
      cleanCategoryIds,
      enableSafeTweaks,
      createRestorePoint,
    }),

  // Cleaner
  scanCleaner: () => invoke<CleanPreview>("cmd_scan_cleaner"),
  executeCleaner: (selectedIds: string[]) =>
    invoke<CleanReport>("cmd_execute_cleaner", { selectedIds }),

  // Drivers & Runtimes
  scanDrivers: (includeWuaOnline: boolean) =>
    invoke<DriverSuiteSnapshot>("cmd_scan_drivers", { includeWuaOnline }),
  exportDriverBackup: (payload: {
    deviceName: string;
    hardwareId: string;
    infName: string;
    driverVersion: string;
    driverDate: string;
  }) => invoke<DriverBackupManifest>("cmd_export_driver_backup", payload),
  installWuaDrivers: (updateIds: string[], matchedInfNames: string[]) =>
    invoke<DriverInstallResult>("cmd_install_wua_drivers", {
      updateIds,
      matchedInfNames,
    }),
  installRuntime: (wingetId: string) =>
    invoke<string>("cmd_install_runtime", { wingetId }),

  // Tuner & Startup
  getTunerOverview: () => invoke<TunerOverview>("cmd_get_tuner_overview"),
  getPerformanceOverview: () => invoke<PerformanceOverview>("cmd_get_performance_overview"),
  shutdownWsl: () => invoke<string>("cmd_shutdown_wsl"),
  setStartupEnabled: (scope: StartupScope, name: string, enabled: boolean) =>
    invoke<void>("cmd_set_startup_enabled", { scope, name, enabled }),
  applySystemTweak: (id: string, enable: boolean) =>
    invoke<string>("cmd_apply_system_tweak", { id, enable }),

  // Toolbox
  runRepairTool: (tool: RepairToolId) =>
    invoke<RepairRunResult>("cmd_run_repair_tool", { tool }),
  scanLargeFiles: (rootPath: string | null, minMb: number) =>
    invoke<DiskAnalysisReport>("cmd_scan_large_files", { rootPath, minMb }),
  cancelLargeFileScan: () => invoke<void>("cmd_cancel_large_file_scan"),
  revealInExplorer: (path: string) =>
    invoke<void>("cmd_reveal_in_explorer", { path }),
  trashFile: (path: string) => invoke<void>("cmd_trash_file", { path }),

  // Rescue Center
  getRescueOverview: () => invoke<RescueOverview>("cmd_get_rescue_overview"),
  getChangeHistory: () => invoke<ChangeRecord[]>("cmd_get_change_history"),
  getProtectionOverview: () => invoke<ProtectionOverview>("cmd_get_protection_overview"),
  getNetworkCommunications: () => invoke<NetworkCommunications>("cmd_get_network_communications"),
  runDefenderMaintenance: (quickScan: boolean) => invoke<string>("cmd_run_defender_maintenance", { quickScan }),
  listWingetUpgrades: () => invoke<string>("cmd_list_winget_upgrades"),
  upgradeWingetPackage: (packageId: string) => invoke<string>("cmd_upgrade_winget_package", { packageId }),
  listWingetPackages: () => invoke<string>("cmd_list_winget_packages"),
  exportReinstallManifest: () => invoke<string>("cmd_export_reinstall_manifest"),
  listPrinters: () => invoke<PrinterQueueItem[]>("cmd_list_printers"),
  clearPrinterQueue: (printerName: string) => invoke<string>("cmd_clear_printer_queue", { printerName }),
  installWingetPackage: (packageId: string) => invoke<string>("cmd_install_winget_package", { packageId }),
  uninstallWingetPackage: (packageId: string) => invoke<string>("cmd_uninstall_winget_package", { packageId }),
  getSystemHealth: () => invoke<SystemHealthOverview>("cmd_get_system_health"),
  openWindowsUpdate: () => invoke<void>("cmd_open_windows_update"),
  getMonthlyMaintenance: () => invoke<boolean>("cmd_get_monthly_maintenance"),
  setMonthlyMaintenance: (enable: boolean) => invoke<string>("cmd_set_monthly_maintenance", { enable }),
  searchWindowsUpdates: () => invoke<WindowsUpdateItem[]>("cmd_search_windows_updates"),
  installWindowsUpdate: (updateId: string) => invoke<WindowsUpdateInstallResult>("cmd_install_windows_update", { updateId }),
  createRestorePoint: (description?: string) =>
    invoke<{
      created: boolean;
      skipped_frequency_guard: boolean;
      message: string;
      created_at: string;
    }>("cmd_create_restore_point", { description: description ?? null }),
  restoreDriverBackup: (id: string) =>
    invoke<string>("cmd_restore_driver_backup", { id }),
  restoreRegistryBackup: (id: string) =>
    invoke<string>("cmd_restore_registry_backup", { id }),

  // GamePulse Turbo
  getDashboardSnapshot: () => invoke<DashboardSnapshot>("get_dashboard_snapshot"),
  setTurboProfile: (profile: TurboProfile) =>
    invoke<DashboardSnapshot>("set_turbo_profile_cmd", { profile }),
  toggleManualGameMode: (active: boolean, targetName?: string) =>
    invoke<DashboardSnapshot>("toggle_manual_game_mode", {
      active,
      targetName: targetName ?? null,
    }),
  containProcessNow: (pid: number) => invoke<string>("contain_process_now", { pid }),
  restoreProcessNow: (pid: number) => invoke<string>("restore_process_now", { pid }),
  updateWhitelist: (entries: string[]) => invoke<AppConfig>("update_whitelist", { entries }),
  addCustomGame: (exeName: string) => invoke<AppConfig>("add_custom_game", { exeName }),
  removeCustomGame: (exeName: string) => invoke<AppConfig>("remove_custom_game", { exeName }),
  updateConfig: (config: AppConfig) => invoke<AppConfig>("update_config", { config }),
  runDnsBenchmark: () => invoke<DnsBenchmarkResult[]>("run_dns_benchmark"),
  applyDns: (primary: string, secondary: string) =>
    invoke<string>("apply_dns", { primary, secondary }),
  resetDns: () => invoke<string>("reset_dns"),
  setNetworkFeature: (feature: string, enable: boolean) =>
    invoke<DashboardSnapshot>("set_network_feature", { feature, enable }),
  getSessionHistory: () => invoke<SessionReport[]>("get_session_history"),
  clearSessionHistory: () => invoke<void>("clear_session_history"),
  triggerFullRollback: () => invoke<DashboardSnapshot>("trigger_full_rollback"),
  setGpuPreference: (exePath: string, preference: number) =>
    invoke<string>("set_gpu_preference", { exePath, preference }),
  elevateToAdmin: (activePage?: string) =>
    invoke<void>("elevate_to_admin", { activePage: activePage ?? null }),
};

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}
