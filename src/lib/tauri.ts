import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  CandidateDownloadResult,
  CandidateInstallResult,
  CatalogSearchReport,
  ChangeRecord,
  CleanPreview,
  CleanReport,
  DashboardSnapshot,
  DiskAnalysisReport,
  DnsBenchmarkResult,
  DriverBackupManifest,
  DriverCandidate,
  DriverInstallResult,
  DriverSuiteSnapshot,
  NetworkCommunications,
  OneClickFixReport,
  OneClickScanReport,
  PerformanceOverview,
  PrinterQueueItem,
  ProtectionOverview,
  RepairRunResult,
  RepairToolId,
  RescueOverview,
  SessionReport,
  StartupScope,
  SystemHealthOverview,
  TunerOverview,
  TurboProfile,
  WindowsUpdateInstallResult,
  WindowsUpdateItem,
} from "../types";

export const DEFAULT_IPC_TIMEOUT_MS = 30_000;
export const LONG_IPC_TIMEOUT_MS = 180_000;
export const VERY_LONG_IPC_TIMEOUT_MS = 600_000;

export type IpcErrorCode =
  "TIMEOUT" | "PERMISSION_DENIED" | "NOT_FOUND" | "CANCELLED" | "INVALID_INPUT" | "BACKEND_ERROR";

export class IpcError extends Error {
  readonly code: IpcErrorCode;
  readonly command: string;
  readonly cause?: unknown;

  constructor(message: string, options: { code: IpcErrorCode; command: string; cause?: unknown }) {
    super(message);
    this.name = "IpcError";
    this.code = options.code;
    this.command = options.command;
    this.cause = options.cause;
  }
}

const VALID_IPC_CODES = new Set<IpcErrorCode>([
  "TIMEOUT",
  "PERMISSION_DENIED",
  "NOT_FOUND",
  "CANCELLED",
  "INVALID_INPUT",
  "BACKEND_ERROR",
]);

function inferErrorCode(message: string): IpcErrorCode {
  const lower = message.toLowerCase();
  if (lower.includes("timeout") || lower.includes("timed out") || lower.includes("tempo limite")) {
    return "TIMEOUT";
  }
  if (
    lower.includes("access is denied") ||
    lower.includes("permission denied") ||
    lower.includes("acesso negado") ||
    lower.includes("administrador") ||
    lower.includes("elevation")
  ) {
    return "PERMISSION_DENIED";
  }
  if (lower.includes("cancel") || lower.includes("abort")) {
    return "CANCELLED";
  }
  if (lower.includes("not found") || lower.includes("não encontrad")) {
    return "NOT_FOUND";
  }
  if (lower.includes("invalid") || lower.includes("inválid")) {
    return "INVALID_INPUT";
  }
  return "BACKEND_ERROR";
}

export function parseIpcError(command: string, err: unknown): IpcError {
  if (err instanceof IpcError) {
    return err;
  }

  let message = "Erro inesperado na comunicação com o sistema.";
  let explicitCode: IpcErrorCode | undefined;

  if (typeof err === "string" && err.trim().length > 0) {
    message = err;
  } else if (err instanceof Error && err.message.trim().length > 0) {
    message = err.message;
  } else if (err && typeof err === "object") {
    const record = err as Record<string, unknown>;
    if (typeof record.message === "string" && record.message.trim().length > 0) {
      message = record.message;
    } else if (typeof record.error === "string" && record.error.trim().length > 0) {
      message = record.error;
    } else {
      try {
        message = JSON.stringify(err);
      } catch {
        message = String(err);
      }
    }
    if (typeof record.code === "string" && VALID_IPC_CODES.has(record.code as IpcErrorCode)) {
      explicitCode = record.code as IpcErrorCode;
    }
  } else if (err !== undefined && err !== null) {
    message = String(err);
  }

  return new IpcError(message, {
    code: explicitCode ?? inferErrorCode(message),
    command,
    cause: err,
  });
}

export async function invokeWithTimeout<T>(
  cmd: string,
  args?: Record<string, unknown>,
  timeoutMs = DEFAULT_IPC_TIMEOUT_MS,
): Promise<T> {
  let timerId: ReturnType<typeof setTimeout> | undefined;

  const timeoutPromise = new Promise<never>((_, reject) => {
    timerId = setTimeout(() => {
      reject(
        new IpcError(
          `Tempo limite excedido (${Math.round(timeoutMs / 1000)}s) ao executar "${cmd}".`,
          { code: "TIMEOUT", command: cmd },
        ),
      );
    }, timeoutMs);
  });

  try {
    const call = args === undefined ? invoke<T>(cmd) : invoke<T>(cmd, args);
    return await Promise.race([call, timeoutPromise]);
  } catch (err) {
    throw parseIpcError(cmd, err);
  } finally {
    if (timerId !== undefined) {
      clearTimeout(timerId);
    }
  }
}

export const api = {
  // 1-Click Care
  runOneClickScan: () =>
    invokeWithTimeout<OneClickScanReport>("cmd_run_one_click_scan", undefined, LONG_IPC_TIMEOUT_MS),
  applyOneClickCare: (
    cleanCategoryIds: string[],
    enableSafeTweaks: boolean,
    createRestorePoint: boolean,
  ) =>
    invokeWithTimeout<OneClickFixReport>(
      "cmd_apply_one_click_care",
      {
        cleanCategoryIds,
        enableSafeTweaks,
        createRestorePoint,
      },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),

  // Cleaner
  scanCleaner: () =>
    invokeWithTimeout<CleanPreview>("cmd_scan_cleaner", undefined, LONG_IPC_TIMEOUT_MS),
  executeCleaner: (selectedIds: string[]) =>
    invokeWithTimeout<CleanReport>("cmd_execute_cleaner", { selectedIds }, LONG_IPC_TIMEOUT_MS),

  // Drivers & Runtimes
  scanDrivers: (includeWuaOnline: boolean) =>
    invokeWithTimeout<DriverSuiteSnapshot>(
      "cmd_scan_drivers",
      { includeWuaOnline },
      LONG_IPC_TIMEOUT_MS,
    ),
  exportDriverBackup: (payload: {
    deviceName: string;
    hardwareId: string;
    infName: string;
    driverVersion: string;
    driverDate: string;
  }) =>
    invokeWithTimeout<DriverBackupManifest>(
      "cmd_export_driver_backup",
      payload,
      LONG_IPC_TIMEOUT_MS,
    ),
  installWuaDrivers: (updateIds: string[], matchedInfNames: string[]) =>
    invokeWithTimeout<DriverInstallResult>(
      "cmd_install_wua_drivers",
      {
        updateIds,
        matchedInfNames,
      },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  installRuntime: (wingetId: string) =>
    invokeWithTimeout<string>("cmd_install_runtime", { wingetId }, VERY_LONG_IPC_TIMEOUT_MS),
  searchDriverCatalogs: (includeOnline?: boolean, forceRefresh?: boolean) =>
    invokeWithTimeout<CatalogSearchReport>(
      "cmd_drivers_search_catalogs",
      {
        includeOnline: includeOnline ?? true,
        forceRefresh: forceRefresh ?? false,
      },
      LONG_IPC_TIMEOUT_MS,
    ),
  downloadDriverCandidate: (candidate: DriverCandidate) =>
    invokeWithTimeout<CandidateDownloadResult>(
      "cmd_drivers_download_candidate",
      { candidate },
      LONG_IPC_TIMEOUT_MS,
    ),
  installDriverCandidate: (candidate: DriverCandidate) =>
    invokeWithTimeout<CandidateInstallResult>(
      "cmd_drivers_install_candidate",
      { candidate },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),

  // Tuner & Startup
  getTunerOverview: () => invokeWithTimeout<TunerOverview>("cmd_get_tuner_overview"),
  getPerformanceOverview: () =>
    invokeWithTimeout<PerformanceOverview>("cmd_get_performance_overview"),
  shutdownWsl: () => invokeWithTimeout<string>("cmd_shutdown_wsl"),
  setStartupEnabled: (scope: StartupScope, name: string, enabled: boolean) =>
    invokeWithTimeout<void>("cmd_set_startup_enabled", { scope, name, enabled }),
  applySystemTweak: (id: string, enable: boolean) =>
    invokeWithTimeout<string>("cmd_apply_system_tweak", { id, enable }),

  // Toolbox
  runRepairTool: (tool: RepairToolId) =>
    invokeWithTimeout<RepairRunResult>("cmd_run_repair_tool", { tool }, VERY_LONG_IPC_TIMEOUT_MS),
  scanLargeFiles: (rootPath: string | null, minMb: number) =>
    invokeWithTimeout<DiskAnalysisReport>(
      "cmd_scan_large_files",
      { rootPath, minMb },
      LONG_IPC_TIMEOUT_MS,
    ),
  cancelLargeFileScan: () => invokeWithTimeout<void>("cmd_cancel_large_file_scan"),
  revealInExplorer: (path: string) => invokeWithTimeout<void>("cmd_reveal_in_explorer", { path }),
  trashFile: (path: string) => invokeWithTimeout<void>("cmd_trash_file", { path }),

  // Rescue Center
  getRescueOverview: () => invokeWithTimeout<RescueOverview>("cmd_get_rescue_overview"),
  getChangeHistory: () => invokeWithTimeout<ChangeRecord[]>("cmd_get_change_history"),
  getProtectionOverview: () => invokeWithTimeout<ProtectionOverview>("cmd_get_protection_overview"),
  getNetworkCommunications: () =>
    invokeWithTimeout<NetworkCommunications>("cmd_get_network_communications"),
  runDefenderMaintenance: (quickScan: boolean) =>
    invokeWithTimeout<string>(
      "cmd_run_defender_maintenance",
      { quickScan },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  listWingetUpgrades: () =>
    invokeWithTimeout<string>("cmd_list_winget_upgrades", undefined, LONG_IPC_TIMEOUT_MS),
  upgradeWingetPackage: (packageId: string) =>
    invokeWithTimeout<string>(
      "cmd_upgrade_winget_package",
      { packageId },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  listWingetPackages: () =>
    invokeWithTimeout<string>("cmd_list_winget_packages", undefined, LONG_IPC_TIMEOUT_MS),
  exportReinstallManifest: () =>
    invokeWithTimeout<string>("cmd_export_reinstall_manifest", undefined, LONG_IPC_TIMEOUT_MS),
  listPrinters: () => invokeWithTimeout<PrinterQueueItem[]>("cmd_list_printers"),
  clearPrinterQueue: (printerName: string) =>
    invokeWithTimeout<string>("cmd_clear_printer_queue", { printerName }),
  installWingetPackage: (packageId: string) =>
    invokeWithTimeout<string>(
      "cmd_install_winget_package",
      { packageId },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  uninstallWingetPackage: (packageId: string) =>
    invokeWithTimeout<string>(
      "cmd_uninstall_winget_package",
      { packageId },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  getSystemHealth: () =>
    invokeWithTimeout<SystemHealthOverview>(
      "cmd_get_system_health",
      undefined,
      LONG_IPC_TIMEOUT_MS,
    ),
  openWindowsUpdate: () => invokeWithTimeout<void>("cmd_open_windows_update"),
  getMonthlyMaintenance: () => invokeWithTimeout<boolean>("cmd_get_monthly_maintenance"),
  setMonthlyMaintenance: (enable: boolean) =>
    invokeWithTimeout<string>("cmd_set_monthly_maintenance", { enable }),
  searchWindowsUpdates: () =>
    invokeWithTimeout<WindowsUpdateItem[]>(
      "cmd_search_windows_updates",
      undefined,
      LONG_IPC_TIMEOUT_MS,
    ),
  installWindowsUpdate: (updateId: string) =>
    invokeWithTimeout<WindowsUpdateInstallResult>(
      "cmd_install_windows_update",
      { updateId },
      VERY_LONG_IPC_TIMEOUT_MS,
    ),
  createRestorePoint: (description?: string) =>
    invokeWithTimeout<{
      created: boolean;
      skipped_frequency_guard: boolean;
      message: string;
      created_at: string;
    }>("cmd_create_restore_point", { description: description ?? null }, LONG_IPC_TIMEOUT_MS),
  restoreDriverBackup: (id: string) =>
    invokeWithTimeout<string>("cmd_restore_driver_backup", { id }, LONG_IPC_TIMEOUT_MS),
  restoreRegistryBackup: (id: string) =>
    invokeWithTimeout<string>("cmd_restore_registry_backup", { id }, LONG_IPC_TIMEOUT_MS),

  // GamePulse Turbo
  getDashboardSnapshot: () => invokeWithTimeout<DashboardSnapshot>("get_dashboard_snapshot"),
  setTurboProfile: (profile: TurboProfile) =>
    invokeWithTimeout<DashboardSnapshot>("set_turbo_profile_cmd", { profile }),
  toggleManualGameMode: (active: boolean, targetName?: string) =>
    invokeWithTimeout<DashboardSnapshot>("toggle_manual_game_mode", {
      active,
      targetName: targetName ?? null,
    }),
  containProcessNow: (pid: number) => invokeWithTimeout<string>("contain_process_now", { pid }),
  restoreProcessNow: (pid: number) => invokeWithTimeout<string>("restore_process_now", { pid }),
  updateWhitelist: (entries: string[]) =>
    invokeWithTimeout<AppConfig>("update_whitelist", { entries }),
  addCustomGame: (exeName: string) => invokeWithTimeout<AppConfig>("add_custom_game", { exeName }),
  removeCustomGame: (exeName: string) =>
    invokeWithTimeout<AppConfig>("remove_custom_game", { exeName }),
  updateConfig: (config: AppConfig) => invokeWithTimeout<AppConfig>("update_config", { config }),
  runDnsBenchmark: () =>
    invokeWithTimeout<DnsBenchmarkResult[]>("run_dns_benchmark", undefined, LONG_IPC_TIMEOUT_MS),
  applyDns: (primary: string, secondary: string) =>
    invokeWithTimeout<string>("apply_dns", { primary, secondary }),
  resetDns: () => invokeWithTimeout<string>("reset_dns"),
  setNetworkFeature: (feature: string, enable: boolean) =>
    invokeWithTimeout<DashboardSnapshot>("set_network_feature", {
      feature,
      enable,
    }),
  getSessionHistory: () => invokeWithTimeout<SessionReport[]>("get_session_history"),
  clearSessionHistory: () => invokeWithTimeout<void>("clear_session_history"),
  triggerFullRollback: () => invokeWithTimeout<DashboardSnapshot>("trigger_full_rollback"),
  setGpuPreference: (exePath: string, preference: number) =>
    invokeWithTimeout<string>("set_gpu_preference", { exePath, preference }),
  elevateToAdmin: (activePage?: string) =>
    invokeWithTimeout<void>("elevate_to_admin", {
      activePage: activePage ?? null,
    }),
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
