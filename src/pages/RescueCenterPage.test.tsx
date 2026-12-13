import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import type { ChangeRecord, DashboardSnapshot, RescueOverview } from "../types";
import { RescueCenterPage } from "./RescueCenterPage";

const {
  getRescueOverviewMock,
  getChangeHistoryMock,
  getMonthlyMaintenanceMock,
  triggerFullRollbackMock,
  restoreDriverBackupMock,
  restoreRegistryBackupMock,
} = vi.hoisted(() => ({
  getRescueOverviewMock: vi.fn<() => Promise<RescueOverview>>(),
  getChangeHistoryMock: vi.fn<() => Promise<ChangeRecord[]>>(),
  getMonthlyMaintenanceMock: vi.fn<() => Promise<boolean>>(),
  triggerFullRollbackMock: vi.fn<() => Promise<DashboardSnapshot>>(),
  restoreDriverBackupMock: vi.fn<(id: string) => Promise<string>>(),
  restoreRegistryBackupMock: vi.fn<(id: string) => Promise<string>>(),
}));

vi.mock("../lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauri")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      getRescueOverview: getRescueOverviewMock,
      getChangeHistory: getChangeHistoryMock,
      getMonthlyMaintenance: getMonthlyMaintenanceMock,
      triggerFullRollback: triggerFullRollbackMock,
      restoreDriverBackup: restoreDriverBackupMock,
      restoreRegistryBackup: restoreRegistryBackupMock,
    },
  };
});

const SAMPLE_OVERVIEW: RescueOverview = {
  app_data_dir: "C:\\ProgramData\\SystemPulse",
  snapshot_path: "C:\\ProgramData\\SystemPulse\\snapshot.json",
  has_pending_runtime_changes: true,
  snapshot_state: {
    throttled_processes: {},
    original_power_plan_guid: null,
    active_qos_policy_name: null,
    paused_services: [],
    wifi_autoconfig_disabled_iface: null,
  },
  restore_points: [
    {
      sequence_number: 10,
      description: "Antes da limpeza",
      creation_time: "2026-01-02T09:00:00Z",
      restore_point_type: "APPLICATION_INSTALL",
    },
  ],
  driver_backups: [
    {
      id: "drv-1",
      device_name: "NVIDIA GeForce RTX",
      hardware_id: "PCI\\VEN_10DE",
      inf_name: "oem12.inf",
      driver_version: "560.70",
      driver_date: "2026-01-01",
      export_dir: "C:\\Backups\\drv-1",
      exported_inf_path: "C:\\Backups\\drv-1\\oem12.inf",
      created_at: "2026-01-02T10:00:00Z",
    },
  ],
  registry_backups: [
    {
      id: "reg-1",
      label: "Limpeza de Registro",
      source_key: "HKCU\\Software\\Orphan",
      file_path: "C:\\Backups\\reg-1.reg",
      created_at: "2026-01-02T10:05:00Z",
      size_bytes: 2048,
    },
  ],
};

const SAMPLE_HISTORY: ChangeRecord[] = [
  {
    id: "chg-1",
    timestamp: "2026-01-02T10:05:00Z",
    action: "Limpeza",
    summary: "10 MB removidos",
    success: true,
    reversible: false,
    rollback_hint: null,
  },
];

function renderPage(isElevated: boolean, onAfterRollback = vi.fn().mockResolvedValue(undefined)) {
  return render(
    <ToastProvider>
      <ConfirmProvider>
        <RescueCenterPage isElevated={isElevated} onAfterRollback={onAfterRollback} />
      </ConfirmProvider>
    </ToastProvider>,
  );
}

describe("RescueCenterPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    getRescueOverviewMock.mockResolvedValue(SAMPLE_OVERVIEW);
    getChangeHistoryMock.mockResolvedValue(SAMPLE_HISTORY);
    getMonthlyMaintenanceMock.mockResolvedValue(false);
    triggerFullRollbackMock.mockResolvedValue({} as DashboardSnapshot);
    restoreDriverBackupMock.mockResolvedValue("Driver reinstalado com sucesso.");
    restoreRegistryBackupMock.mockResolvedValue("Backup .reg restaurado.");
  });

  afterEach(() => {
    cleanup();
  });

  it("gates admin actions when not elevated and unlocks them when elevated", async () => {
    const { rerender } = renderPage(false);

    await screen.findByText("NVIDIA GeForce RTX");
    expect(screen.getByRole("button", { name: /Ponto \(Admin\)/i })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Admin" })).toBeDisabled();

    rerender(
      <ToastProvider>
        <ConfirmProvider>
          <RescueCenterPage
            isElevated={true}
            onAfterRollback={vi.fn().mockResolvedValue(undefined)}
          />
        </ConfirmProvider>
      </ToastProvider>,
    );

    expect(screen.getByRole("button", { name: /Criar Ponto de Restauração/i })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Reinstalar Backup" })).toBeEnabled();
  });

  it("remains resilient via Promise.allSettled when one loader IPC rejects", async () => {
    getChangeHistoryMock.mockRejectedValueOnce(new Error("Histórico corrompido"));

    renderPage(true);

    // Overview still renders despite history failing
    expect(await screen.findByText("NVIDIA GeForce RTX")).toBeInTheDocument();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/Histórico corrompido/i);
  });

  it("requires confirmation modal before Rollback Runtime, Restore Driver, and Restore Registry", async () => {
    const onAfterRollback = vi.fn().mockResolvedValue(undefined);
    renderPage(true, onAfterRollback);

    await screen.findByText("NVIDIA GeForce RTX");

    // 1. Rollback Runtime: cancel then confirm
    fireEvent.click(screen.getByRole("button", { name: /Rollback Runtime/i }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(triggerFullRollbackMock).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /Rollback Runtime/i }));
    fireEvent.click(screen.getByRole("button", { name: "Executar Rollback" }));
    await waitFor(() => {
      expect(triggerFullRollbackMock).toHaveBeenCalledTimes(1);
      expect(onAfterRollback).toHaveBeenCalledTimes(1);
    });

    // 2. Restore Driver Backup
    fireEvent.click(screen.getByRole("button", { name: "Reinstalar Backup" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Reinstalar" }));
    await waitFor(() => {
      expect(restoreDriverBackupMock).toHaveBeenCalledWith("drv-1");
    });

    // 3. Restore Registry Backup
    fireEvent.click(screen.getByRole("button", { name: "Restaurar .reg" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    const confirmButtons = screen.getAllByRole("button", { name: "Restaurar .reg" });
    const confirmButton = confirmButtons[confirmButtons.length - 1];
    expect(confirmButton).toBeDefined();
    if (confirmButton) fireEvent.click(confirmButton);
    await waitFor(() => {
      expect(restoreRegistryBackupMock).toHaveBeenCalledWith("reg-1");
    });
  });
});
