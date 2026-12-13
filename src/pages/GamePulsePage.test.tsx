import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider } from "../components/ConfirmDialog";
import { ToastProvider } from "../components/ToastProvider";
import * as perfHistory from "../lib/performanceHistory";
import { api } from "../lib/tauri";
import type { DashboardSnapshot } from "../types";
import { GamePulsePage } from "./GamePulsePage";

vi.mock("../lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/tauri")>();
  return {
    ...actual,
    api: {
      ...actual.api,
      setTurboProfile: vi.fn(),
      toggleManualGameMode: vi.fn(),
      containProcessNow: vi.fn(),
      restoreProcessNow: vi.fn(),
      runDnsBenchmark: vi.fn(),
      applyDns: vi.fn(),
      resetDns: vi.fn(),
      getSessionHistory: vi.fn(),
      clearSessionHistory: vi.fn(),
      triggerFullRollback: vi.fn(),
      updateWhitelist: vi.fn(),
      addCustomGame: vi.fn(),
      removeCustomGame: vi.fn(),
      updateConfig: vi.fn(),
    },
  };
});

function createSnapshot(overrides?: Partial<DashboardSnapshot>): DashboardSnapshot {
  return {
    mode: "idle",
    turbo_profile: "gaming",
    active_game: null,
    is_elevated: true,
    cpu_total_pct: 24.5,
    ram_used_gb: 10.2,
    ram_total_gb: 32.0,
    ram_used_pct: 32,
    topology: {
      total_logical: 16,
      is_hybrid: true,
      full_mask: 65535,
      background_target_mask: 61440,
      summary: "8P + 8E (16 threads)",
    },
    gpu: {
      available: true,
      name: "RTX 4070",
      utilization_pct: 18,
      temperature_c: 44,
      vram_used_mb: 1800,
      vram_total_mb: 12288,
      vram_used_pct: 14.6,
      power_watts: 35,
      clock_mhz: 2100,
      hags_enabled: true,
      game_mode_enabled: true,
      gpu_hogs_count: 0,
    },
    processes: [
      {
        pid: 4242,
        exe_name: "updater.exe",
        exe_path: "C:\\Program Files\\Updater\\updater.exe",
        cpu_pct: 14.2,
        memory_mb: 256,
        disk_kbps: 10,
        net_endpoints: 1,
        gpu_pct: 0,
        vram_mb: 0,
        impact_score: 18.4,
        containment: "normal",
        containment_detail: null,
      },
    ],
    contained_count: 0,
    network: {
      current_ping_ms: 19.5,
      avg_ping_ms: 20.1,
      jitter_ms: 1.4,
      packet_loss_pct: 0,
      samples: [],
      qos_active: false,
      updates_paused: false,
      mmcss_active: true,
      wifi_scan_suppressed: false,
      active_dns: ["1.1.1.1"],
    },
    config: {
      auto_contain_enabled: true,
      auto_power_plan: true,
      smart_ram_trim: true,
      auto_qos_dscp: true,
      auto_pause_updates: true,
      auto_mmcss: true,
      wifi_scan_suppression_opt_in: false,
      cpu_threshold_pct: 15,
      ram_trim_threshold_pct: 80,
      impact_threshold: 12,
      run_at_startup: false,
      user_whitelist: ["discord.exe"],
      custom_games: ["valorant.exe"],
      turbo_profile: "gaming",
    },
    snapshot_path: "C:\\ProgramData\\SystemPulse\\snapshot.json",
    last_status_message: null,
    ...overrides,
  };
}

function renderGamePulsePage(
  snapshot: DashboardSnapshot | null,
  onRefresh = vi.fn().mockResolvedValue(undefined),
) {
  return render(
    <ToastProvider>
      <ConfirmProvider>
        <GamePulsePage snapshot={snapshot} onRefresh={onRefresh} />
      </ConfirmProvider>
    </ToastProvider>,
  );
}

describe("GamePulsePage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders a loading state cleanly when snapshot is null", () => {
    renderGamePulsePage(null);
    expect(screen.getByText(/Carregando telemetria do GamePulse Turbo/i)).toBeInTheDocument();
  });

  it("renders valid snapshot and switches across sub-tabs with semantic roles", async () => {
    vi.mocked(api.getSessionHistory).mockResolvedValue([]);
    renderGamePulsePage(createSnapshot());

    expect(screen.getByText("24.5%")).toBeInTheDocument();
    expect(screen.getByText("updater.exe")).toBeInTheDocument();

    const tablist = screen.getByRole("tablist", { name: "Seções do GamePulse" });
    expect(tablist).toBeInTheDocument();

    const liveTab = screen.getByRole("tab", { name: "Processos & Contenção" });
    const perfTab = screen.getByRole("tab", { name: "Histórico de Desempenho" });
    const netTab = screen.getByRole("tab", { name: "Rede & DNS Benchmark" });
    const historyTab = screen.getByRole("tab", { name: "Relatórios Pós-Partida" });
    const rulesTab = screen.getByRole("tab", { name: "Regras & Whitelist" });

    expect(liveTab).toHaveAttribute("aria-selected", "true");

    fireEvent.click(perfTab);
    expect(perfTab).toHaveAttribute("aria-selected", "true");
    expect(liveTab).toHaveAttribute("aria-selected", "false");
    expect(screen.getByText("Uso do sistema")).toBeInTheDocument();

    fireEvent.click(netTab);
    expect(netTab).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText(/DNS Ativo: 1\.1\.1\.1/i)).toBeInTheDocument();

    fireEvent.click(historyTab);
    expect(historyTab).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByText(/Nenhuma sessão encerrada ainda/i)).toBeInTheDocument();

    fireEvent.click(rulesTab);
    expect(rulesTab).toHaveAttribute("aria-selected", "true");
    expect(screen.getByLabelText("Adicionar executável na whitelist")).toBeInTheDocument();
    expect(screen.getByLabelText("Adicionar jogo manual")).toBeInTheDocument();
  });

  it("shows a confirmation dialog before clearing local performance history", async () => {
    const now = Date.now();
    localStorage.setItem(
      perfHistory.PERFORMANCE_HISTORY_KEY,
      JSON.stringify([
        { at: now - 60_000, cpu: 20, ram: 40, gpu: 10, ping: 18 },
        { at: now - 30_000, cpu: 30, ram: 45, gpu: 15, ping: 22 },
      ]),
    );
    const clearSpy = vi.spyOn(perfHistory, "clearPerformanceHistory");

    renderGamePulsePage(createSnapshot());

    fireEvent.click(screen.getByRole("tab", { name: "Histórico de Desempenho" }));
    const clearButton = screen.getByRole("button", { name: "Limpar" });
    expect(clearButton).not.toBeDisabled();

    // First click: cancel -> history must remain intact
    fireEvent.click(clearButton);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(clearSpy).not.toHaveBeenCalled();

    // Second click: confirm -> history is cleared via helper
    fireEvent.click(clearButton);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Apagar" }));

    await waitFor(() => {
      expect(clearSpy).toHaveBeenCalledTimes(1);
    });
    expect(localStorage.getItem(perfHistory.PERFORMANCE_HISTORY_KEY)).toBeNull();
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Histórico local de desempenho apagado.",
    );
  });

  it("does not re-read localStorage on every 3s snapshot tick", () => {
    const now = Date.now();
    localStorage.setItem(
      perfHistory.PERFORMANCE_HISTORY_KEY,
      JSON.stringify([{ at: now, cpu: 20, ram: 40, gpu: 10, ping: 18 }]),
    );
    const getItemSpy = vi.spyOn(Storage.prototype, "getItem");

    const { rerender } = renderGamePulsePage(createSnapshot({ cpu_total_pct: 25 }));
    const initialReads = getItemSpy.mock.calls.length;

    rerender(
      <ToastProvider>
        <ConfirmProvider>
          <GamePulsePage
            snapshot={createSnapshot({ cpu_total_pct: 30 })}
            onRefresh={vi.fn().mockResolvedValue(undefined)}
          />
        </ConfirmProvider>
      </ToastProvider>,
    );

    expect(getItemSpy.mock.calls.length).toBe(initialReads);
  });

  it("toasts IPC errors when containing a process fails", async () => {
    vi.mocked(api.containProcessNow).mockRejectedValue(new Error("Acesso negado ao PID 4242"));

    renderGamePulsePage(createSnapshot());

    fireEvent.click(screen.getByRole("button", { name: "Conter" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Acesso negado ao PID 4242");
  });
});
