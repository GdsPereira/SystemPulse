import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import { api } from "../lib/tauri";
import type { CatalogSearchReport, DriverCandidate, DriverSuiteSnapshot } from "../types";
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
      searchDriverCatalogs: vi.fn(),
      downloadDriverCandidate: vi.fn(),
      installDriverCandidate: vi.fn(),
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

function createCatalogReport(overrides?: Partial<CatalogSearchReport>): CatalogSearchReport {
  const candidates: DriverCandidate[] = [
    {
      id: "cand-ms-1",
      device_name: "Realtek PCIe 2.5GbE Family Controller",
      device_hwid: "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043&REV_05",
      matched_hwid: "PCI\\VEN_10EC&DEV_8125&SUBSYS_87D71043&REV_05",
      match_rank: "exact_subsys_rev",
      source_tier: "microsoft_catalog",
      source_label: "Microsoft Update Catalog",
      installed_version: "10.71.312.2024",
      candidate_version: "10.73.815.2025",
      candidate_date: "2025-08-15",
      download_url: "https://catalog.s.download.windowsupdate.com/realtek.cab",
      expected_sha256: "a".repeat(64),
      size_bytes: 2_500_000,
      changelog_url: "https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid=1",
      install_kind: "inf_cab",
      trust_status: "verified",
      verdict: "upgrade",
    },
    {
      id: "cand-oem-1",
      device_name: "Intel Chipset Serial IO",
      device_hwid: "PCI\\VEN_8086&DEV_51E8",
      matched_hwid: "PCI\\VEN_8086&DEV_51E8",
      match_rank: "subsys",
      source_tier: "oem_official",
      source_label: "Dell Command",
      installed_version: "30.100.2221.20",
      candidate_version: "30.100.2417.30",
      candidate_date: "2025-05-01",
      download_url: "https://dl.dell.com/FOLDER123/chipset.exe",
      expected_sha256: "b".repeat(64),
      size_bytes: 5_200_000,
      changelog_url: null,
      install_kind: "verified_installer",
      trust_status: "verified",
      verdict: "upgrade",
    },
    {
      id: "cand-si-1",
      device_name: "NVIDIA GeForce RTX 4070",
      device_hwid: "PCI\\VEN_10DE&DEV_2786",
      matched_hwid: "PCI\\VEN_10DE&DEV_2786",
      match_rank: "vendor_device",
      source_tier: "silicon_vendor",
      source_label: "NVIDIA",
      installed_version: "32.0.15.6094",
      candidate_version: "32.0.15.7242",
      candidate_date: "2025-02-20",
      download_url: "https://www.nvidia.com/Download/index.aspx",
      expected_sha256: null,
      size_bytes: null,
      changelog_url: "https://us.download.nvidia.com/Windows/572.42/release-notes.pdf",
      install_kind: "official_portal",
      trust_status: "unsigned",
      verdict: "upgrade",
    },
  ];

  return {
    candidates,
    sources_queried: ["Microsoft Update Catalog", "Dell Command", "NVIDIA"],
    cache_hit: false,
    searched_at: "2026-01-10T15:30:00Z",
    warnings: [],
    ...overrides,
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

  it("renders multi-source candidates with source/trust badges, version diff, and changelog", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.searchDriverCatalogs).mockResolvedValue(createCatalogReport());

    renderDriversPage();

    const searchBtn = await screen.findByRole("button", { name: /Buscar Catálogos Oficiais/i });
    fireEvent.click(searchBtn);

    await waitFor(() => {
      expect(api.searchDriverCatalogs).toHaveBeenCalledWith(true, false);
    });

    expect(await screen.findByText("Realtek PCIe 2.5GbE Family Controller")).toBeInTheDocument();
    expect(screen.getByText("Intel Chipset Serial IO")).toBeInTheDocument();
    expect(screen.getByText("NVIDIA GeForce RTX 4070")).toBeInTheDocument();

    // Source badges
    expect(screen.getByText("Microsoft Catalog")).toBeInTheDocument();
    expect(screen.getByText("OEM Oficial • Dell Command")).toBeInTheDocument();
    expect(screen.getByText("Vendor: NVIDIA")).toBeInTheDocument();

    // Trust & HWID badges
    expect(screen.getAllByText(/WHQL \/ WinVerifyTrust/i).length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText("SHA-256").length).toBe(2);
    expect(screen.getByText("HWID Exato")).toBeInTheDocument();

    // Version diff & changelog
    expect(screen.getByText("10.71.312.2024")).toBeInTheDocument();
    expect(screen.getByText("10.73.815.2025")).toBeInTheDocument();
    expect(screen.getByText(/2025-08-15/)).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: /Changelog/i }).length).toBe(2);
  });

  it("filters candidates by source tier and supports force refresh", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.searchDriverCatalogs).mockResolvedValue(createCatalogReport());

    renderDriversPage();

    fireEvent.click(await screen.findByRole("button", { name: /Buscar Catálogos Oficiais/i }));
    await screen.findByText("Intel Chipset Serial IO");

    const oemFilterBtn = screen.getByRole("button", { name: /OEM Oficial \(1\)/i });
    fireEvent.click(oemFilterBtn);
    expect(oemFilterBtn).toHaveAttribute("aria-pressed", "true");

    expect(screen.getByText("Intel Chipset Serial IO")).toBeInTheDocument();
    expect(screen.queryByText("Realtek PCIe 2.5GbE Family Controller")).not.toBeInTheDocument();
    expect(screen.queryByText("NVIDIA GeForce RTX 4070")).not.toBeInTheDocument();

    const msFilterBtn = screen.getByRole("button", { name: /Microsoft Catalog \(1\)/i });
    fireEvent.click(msFilterBtn);
    expect(screen.getByText("Realtek PCIe 2.5GbE Family Controller")).toBeInTheDocument();
    expect(screen.queryByText("Intel Chipset Serial IO")).not.toBeInTheDocument();

    const forceRefreshBtn = screen.getByRole("button", { name: /Forçar Atualização/i });
    fireEvent.click(forceRefreshBtn);
    await waitFor(() => {
      expect(api.searchDriverCatalogs).toHaveBeenLastCalledWith(true, true);
    });
  });

  it("opens ConfirmDialog before calling installDriverCandidate and shows reboot notice", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.searchDriverCatalogs).mockResolvedValue(
      createCatalogReport({
        candidates: createCatalogReport().candidates.slice(0, 1),
      }),
    );
    vi.mocked(api.installDriverCandidate).mockResolvedValue({
      candidate_id: "cand-ms-1",
      installed: true,
      reboot_required: true,
      restore_point_created: true,
      restore_point_message: "Ponto de restauração criado.",
      backup_exported: true,
      backup_id: "bak-ms-1",
      trust_report: {
        status: "verified",
        signer: "Microsoft Windows Hardware Compatibility Publisher",
        win_status_code: 0,
        detail: "Assinatura verificada.",
      },
      staging_cleaned: true,
      exit_code: 3010,
      messages: ["Instalado com sucesso."],
    });

    renderDriversPage(true);

    fireEvent.click(await screen.findByRole("button", { name: /Buscar Catálogos Oficiais/i }));
    await screen.findByText("Realtek PCIe 2.5GbE Family Controller");

    const installBtn = screen.getByRole("button", { name: /Instalação Guiada Segura/i });
    fireEvent.click(installBtn);

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent(/backup do driver \.inf/i);
    expect(dialog).toHaveTextContent(/Ponto de Restauração/i);
    expect(dialog).toHaveTextContent(/WinVerifyTrust/i);
    expect(api.installDriverCandidate).not.toHaveBeenCalled();

    // Confirm installation
    fireEvent.click(screen.getByRole("button", { name: /Instalar com Segurança/i }));

    await waitFor(() => {
      expect(api.installDriverCandidate).toHaveBeenCalledTimes(1);
    });
    expect(
      await screen.findByRole("status", { name: /Reinicialização recomendada/i }),
    ).toHaveTextContent(/reinicialização/i);
  });

  it("disables safe install button when not elevated", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.searchDriverCatalogs).mockResolvedValue(
      createCatalogReport({
        candidates: createCatalogReport().candidates.slice(0, 1),
      }),
    );

    renderDriversPage(false);

    fireEvent.click(await screen.findByRole("button", { name: /Buscar Catálogos Oficiais/i }));
    await screen.findByText("Realtek PCIe 2.5GbE Family Controller");

    const installBtn = screen.getByRole("button", {
      name: /Instalação Guiada Segura \(Requer Admin\)/i,
    });
    expect(installBtn).toBeDisabled();
  });

  it("renders cache/offline indicator and warnings banner gracefully", async () => {
    vi.mocked(api.scanDrivers).mockResolvedValue(createSnapshot());
    vi.mocked(api.searchDriverCatalogs).mockResolvedValue(
      createCatalogReport({
        candidates: [],
        cache_hit: true,
        sources_queried: ["Microsoft Update Catalog", "Dell Command"],
        warnings: [
          "Catálogo OEM Dell temporariamente indisponível (HTTP 503).",
          "Exibindo dados em cache local.",
        ],
      }),
    );

    renderDriversPage();

    fireEvent.click(await screen.findByRole("button", { name: /Buscar Catálogos Oficiais/i }));

    expect(await screen.findByText(/Cache Local \(Offline\/TTL\)/i)).toBeInTheDocument();
    expect(screen.getByText(/Fontes: Microsoft Update Catalog, Dell Command/i)).toBeInTheDocument();
    const warningsBanner = screen.getByRole("status", { name: /Avisos da consulta de catálogos/i });
    expect(warningsBanner).toHaveTextContent(
      "Catálogo OEM Dell temporariamente indisponível (HTTP 503).",
    );
    expect(warningsBanner).toHaveTextContent("Exibindo dados em cache local.");
  });
});
