import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import { api } from "../lib/tauri";
import type { DriverSuiteSnapshot } from "../types";
import { DriversPage } from "./DriversPage";

vi.mock("../lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauri")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      scanDrivers: vi.fn(),
      exportDriverBackup: vi.fn(),
      installWuaDrivers: vi.fn(),
      installRuntime: vi.fn(),
    },
  };
});

function createSnapshot(): DriverSuiteSnapshot {
  return {
    devices: [
      {
        id: "dev-gpu",
        name: "NVIDIA GeForce RTX 4070",
        manufacturer: "NVIDIA",
        class_name: "Display",
        category: "gpu",
        hardware_ids: ["PCI\\VEN_10DE&DEV_2786"],
        compatible_ids: [],
        driver_version: "32.0.15.6094",
        driver_date: "2025-01-15",
        provider_name: "NVIDIA",
        inf_name: "oem12.inf",
        is_oem_inf: true,
        problem_code: null,
        status: "healthy",
      },
      {
        id: "dev-net",
        name: "Realtek PCIe 2.5GbE Family Controller",
        manufacturer: "Realtek",
        class_name: "Net",
        category: "network",
        hardware_ids: ["PCI\\VEN_10EC&DEV_8125"],
        compatible_ids: [],
        driver_version: "10.71.312.2024",
        driver_date: "2024-03-12",
        provider_name: "Realtek",
        inf_name: "oem44.inf",
        is_oem_inf: true,
        problem_code: null,
        status: "healthy",
      },
    ],
    gpu_summaries: [],
    runtimes: [
      {
        id: "vcredist",
        name: "Visual C++ 2015-2022 Redistributable",
        winget_id: "Microsoft.VCRedist.2015+.x64",
        installed: false,
        version: null,
        description: "Bibliotecas C++ essenciais para jogos.",
      },
    ],
    wua: { status: "ok", updates: [] },
    total_devices: 2,
    problem_devices_count: 0,
    missing_runtimes_count: 1,
  };
}

function renderDriversPage(isElevated = true) {
  return render(
    <ToastProvider>
      <ConfirmProvider>
        <DriversPage isElevated={isElevated} />
      </ConfirmProvider>
    </ToastProvider>,
  );
}

describe("DriversPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it("exports the filtered device rather than index 0 of the unfiltered list", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.exportDriverBackup).mockResolvedValue({
      id: "bak-1",
      device_name: "Realtek PCIe 2.5GbE Family Controller",
      hardware_id: "PCI\\VEN_10EC&DEV_8125",
      inf_name: "oem44.inf",
      driver_version: "10.71.312.2024",
      driver_date: "2024-03-12",
      export_dir: "C:\\Backups\\oem44",
      exported_inf_path: "C:\\Backups\\oem44\\oem44.inf",
      created_at: "2026-01-01T00:00:00Z",
    });

    renderDriversPage();

    const devicesTab = await screen.findByRole("tab", { name: /Dispositivos PnP \(2\)/i });
    fireEvent.click(devicesTab);
    expect(devicesTab).toHaveAttribute("aria-selected", "true");

    const filterInput = screen.getByLabelText("Filtrar dispositivos PnP");
    fireEvent.change(filterInput, { target: { value: "Realtek" } });

    expect(screen.getByText("Realtek PCIe 2.5GbE Family Controller")).toBeInTheDocument();
    expect(screen.queryByText("NVIDIA GeForce RTX 4070")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Exportar \.INF/i }));

    await waitFor(() => {
      expect(api.exportDriverBackup).toHaveBeenCalledTimes(1);
    });
    expect(api.exportDriverBackup).toHaveBeenCalledWith({
      deviceName: "Realtek PCIe 2.5GbE Family Controller",
      hardwareId: "PCI\\VEN_10EC&DEV_8125",
      infName: "oem44.inf",
      driverVersion: "10.71.312.2024",
      driverDate: "2024-03-12",
    });
    expect(await screen.findByRole("status")).toHaveTextContent("oem44.inf");
  });

  it("switches between sub-tabs with semantic tab roles", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());

    renderDriversPage();

    const tablist = await screen.findByRole("tablist", { name: "Seções de drivers" });
    expect(tablist).toBeInTheDocument();

    const updatesTab = screen.getByRole("tab", { name: /Atualizações WU/i });
    const devicesTab = screen.getByRole("tab", { name: /Dispositivos PnP/i });
    const runtimesTab = screen.getByRole("tab", { name: /Game Runtimes/i });

    expect(updatesTab).toHaveAttribute("aria-selected", "true");
    expect(devicesTab).toHaveAttribute("aria-selected", "false");

    fireEvent.click(runtimesTab);
    expect(runtimesTab).toHaveAttribute("aria-selected", "true");
    expect(updatesTab).toHaveAttribute("aria-selected", "false");
    expect(screen.getByText("Visual C++ 2015-2022 Redistributable")).toBeInTheDocument();
  });

  it("displays an error toast when scanning drivers fails", async () => {
    vi.mocked(api.scanDrivers).mockRejectedValue(new Error("Falha ao consultar SetupAPI"));

    renderDriversPage();

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Falha ao consultar SetupAPI");
  });
});
