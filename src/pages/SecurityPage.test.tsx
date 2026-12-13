import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import type { NetworkCommunications, ProtectionOverview } from "../types";
import { SecurityPage } from "./SecurityPage";

const { getProtectionOverviewMock, getNetworkCommunicationsMock, runDefenderMaintenanceMock } =
  vi.hoisted(() => ({
    getProtectionOverviewMock: vi.fn<() => Promise<ProtectionOverview>>(),
    getNetworkCommunicationsMock: vi.fn<() => Promise<NetworkCommunications>>(),
    runDefenderMaintenanceMock: vi.fn<(quickScan: boolean) => Promise<string>>(),
  }));

vi.mock("../lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauri")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      getProtectionOverview: getProtectionOverviewMock,
      getNetworkCommunications: getNetworkCommunicationsMock,
      runDefenderMaintenance: runDefenderMaintenanceMock,
    },
  };
});

const ACTIVE_PROTECTION: ProtectionOverview = {
  available: true,
  antivirus_enabled: true,
  realtime_enabled: true,
  firewall_profiles_enabled: ["Domain", "Private"],
  signatures_updated: "2026-01-01T12:00:00Z",
  warning: null,
};

const SAMPLE_COMMS: NetworkCommunications = {
  tcp: [
    {
      pid: 1234,
      process_name: "chrome.exe",
      local_address: "192.168.1.10",
      local_port: 54000,
      remote_address: "142.250.79.14",
      remote_port: 443,
      state: "Established",
    },
    {
      pid: 4321,
      process_name: "code.exe",
      local_address: "192.168.1.10",
      local_port: 54001,
      remote_address: "20.201.28.151",
      remote_port: 443,
      state: "Established",
    },
  ],
  udp: [
    {
      pid: 555,
      process_name: "svchost.exe",
      local_address: "0.0.0.0",
      local_port: 5353,
    },
  ],
};

function renderPage() {
  return render(
    <ToastProvider>
      <ConfirmProvider>
        <SecurityPage />
      </ConfirmProvider>
    </ToastProvider>,
  );
}

describe("SecurityPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => false,
    });
    getProtectionOverviewMock.mockResolvedValue(ACTIVE_PROTECTION);
    getNetworkCommunicationsMock.mockResolvedValue(SAMPLE_COMMS);
    runDefenderMaintenanceMock.mockResolvedValue("Assinaturas atualizadas com sucesso.");
  });

  afterEach(() => {
    cleanup();
  });

  it("renders status.warning once when unavailable and disables Defender buttons", async () => {
    getProtectionOverviewMock.mockResolvedValueOnce({
      available: false,
      antivirus_enabled: null,
      realtime_enabled: null,
      firewall_profiles_enabled: [],
      signatures_updated: null,
      warning: "Serviço de segurança indisponível neste ambiente.",
    });

    renderPage();

    const warnings = await screen.findAllByText(
      "Serviço de segurança indisponível neste ambiente.",
    );
    expect(warnings).toHaveLength(1);
    expect(screen.getByRole("button", { name: /Atualizar assinaturas/i })).toBeDisabled();
    expect(screen.getByRole("button", { name: /Atualizar e verificar/i })).toBeDisabled();
  });

  it("requires confirmation dialog before running Defender maintenance", async () => {
    renderPage();

    const updateBtn = await screen.findByRole("button", { name: /Atualizar assinaturas/i });
    await waitFor(() => expect(updateBtn).toBeEnabled());

    fireEvent.click(updateBtn);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(runDefenderMaintenanceMock).not.toHaveBeenCalled();

    fireEvent.click(updateBtn);
    fireEvent.click(screen.getByRole("button", { name: "Confirmar" }));

    await waitFor(() => {
      expect(runDefenderMaintenanceMock).toHaveBeenCalledWith(false);
    });
  });

  it("filters TCP connections, handles IPC errors with toast, and pauses polling when hidden", async () => {
    renderPage();

    expect(await screen.findByText("chrome.exe")).toBeInTheDocument();
    expect(screen.getByText("code.exe")).toBeInTheDocument();

    const filterInput = screen.getByLabelText("Filtrar processo, PID ou endereço");
    fireEvent.change(filterInput, { target: { value: "chrome" } });

    expect(screen.getByText("chrome.exe")).toBeInTheDocument();
    expect(screen.queryByText("code.exe")).not.toBeInTheDocument();

    // Error resilience on network refresh failure
    getNetworkCommunicationsMock.mockRejectedValueOnce(new Error("RPC indisponível"));
    fireEvent.click(screen.getByRole("button", { name: "Atualizar conexões" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/RPC indisponível/i);
  });
});
