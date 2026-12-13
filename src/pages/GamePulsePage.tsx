import { Activity, Cpu, Gauge, Play, RotateCcw, Sliders, Square, Wifi } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { LiveProcessesTab } from "../components/gamepulse/LiveProcessesTab";
import { NetworkDnsTab } from "../components/gamepulse/NetworkDnsTab";
import { PerformanceTab } from "../components/gamepulse/PerformanceTab";
import { RulesTab } from "../components/gamepulse/RulesTab";
import { SessionHistoryTab } from "../components/gamepulse/SessionHistoryTab";
import { useToast } from "../components/ToastProvider";
import {
  clearPerformanceHistory,
  loadPerformanceHistory,
  PERFORMANCE_SAMPLE_INTERVAL_MS,
  type PerformanceSample,
} from "../lib/performanceHistory";
import { api } from "../lib/tauri";
import type {
  DashboardSnapshot,
  DnsBenchmarkResult,
  SessionReport,
  TurboProfile,
} from "../types";

interface GamePulsePageProps {
  snapshot: DashboardSnapshot | null;
  onRefresh: () => Promise<void>;
}

type GamePulseSubTab = "live" | "performance" | "network" | "history" | "rules";

const PERFORMANCE_RETENTION_MS = 24 * 60 * 60 * 1000;

function toErrorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function GamePulsePage({ snapshot, onRefresh }: GamePulsePageProps) {
  const toast = useToast();
  const confirm = useConfirm();

  const [subTab, setSubTab] = useState<GamePulseSubTab>("live");
  const [manualName, setManualName] = useState("Modo Jogo Manual");
  const [dnsResults, setDnsResults] = useState<DnsBenchmarkResult[]>([]);
  const [history, setHistory] = useState<SessionReport[]>([]);
  const [newWhitelist, setNewWhitelist] = useState("");
  const [newGame, setNewGame] = useState("");
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [performanceHistory, setPerformanceHistory] = useState<PerformanceSample[]>(
    loadPerformanceHistory,
  );

  // Update in-memory performance history when a new sample interval has elapsed,
  // avoiding localStorage reads/JSON.parse on every 3s snapshot tick.
  useEffect(() => {
    if (!snapshot) return;
    const now = Date.now();
    setPerformanceHistory((prev) => {
      const lastAt = prev.length > 0 ? prev[prev.length - 1].at : 0;
      if (lastAt > 0 && now - lastAt < PERFORMANCE_SAMPLE_INTERVAL_MS) {
        return prev;
      }
      const cutoff = now - PERFORMANCE_RETENTION_MS;
      const sample: PerformanceSample = {
        at: now,
        cpu: snapshot.cpu_total_pct,
        ram: snapshot.ram_used_pct,
        gpu: snapshot.gpu.available ? snapshot.gpu.utilization_pct : null,
        ping: snapshot.network.current_ping_ms,
      };
      return [...prev.filter((item) => item.at >= cutoff), sample];
    });
  }, [snapshot]);

  useEffect(() => {
    if (subTab !== "history") return;
    let cancelled = false;
    void api
      .getSessionHistory()
      .then((items) => {
        if (!cancelled) setHistory(items);
      })
      .catch((e) => {
        if (!cancelled) toast.error(toErrorMessage(e));
      });
    return () => {
      cancelled = true;
    };
  }, [subTab, toast]);

  const runAction = useCallback(
    async (key: string, action: () => Promise<void>) => {
      if (busyKey === key) return;
      setBusyKey(key);
      try {
        await action();
      } catch (e) {
        toast.error(toErrorMessage(e));
      } finally {
        setBusyKey((prev) => (prev === key ? null : prev));
      }
    },
    [busyKey, toast],
  );

  if (!snapshot) {
    return <div className="card">Carregando telemetria do GamePulse Turbo...</div>;
  }

  const isGaming = snapshot.mode === "gaming";

  const handleProfileChange = (profile: TurboProfile) => {
    void runAction(`profile:${profile}`, async () => {
      await api.setTurboProfile(profile);
      await onRefresh();
    });
  };

  const handleToggleManual = () => {
    void runAction("manual-toggle", async () => {
      await api.toggleManualGameMode(!isGaming, manualName);
      await onRefresh();
    });
  };

  const handleRollback = () => {
    void runAction("rollback", async () => {
      await api.triggerFullRollback();
      await onRefresh();
      toast.success("Rollback completo concluído.");
    });
  };

  const handleContain = (pid: number) => {
    void runAction(`contain:${pid}`, async () => {
      const msg = await api.containProcessNow(pid);
      toast.success(msg);
      await onRefresh();
    });
  };

  const handleRestore = (pid: number) => {
    void runAction(`restore:${pid}`, async () => {
      const msg = await api.restoreProcessNow(pid);
      toast.success(msg);
      await onRefresh();
    });
  };

  const handleDnsBench = () => {
    void runAction("dns-bench", async () => {
      setDnsResults(await api.runDnsBenchmark());
    });
  };

  const handleResetDns = () => {
    void runAction("dns-reset", async () => {
      const msg = await api.resetDns();
      toast.success(msg);
      await onRefresh();
    });
  };

  const handleApplyDns = (primary: string, secondary: string) => {
    void runAction(`dns-apply:${primary}`, async () => {
      const msg = await api.applyDns(primary, secondary);
      toast.success(msg);
      await onRefresh();
    });
  };

  const handleClearPerformanceHistory = async () => {
    const accepted = await confirm({
      title: "Apagar histórico de desempenho?",
      description: "Esta ação removerá o histórico local de desempenho salvo neste computador.",
      confirmLabel: "Apagar",
      variant: "destructive",
    });
    if (!accepted) return;
    clearPerformanceHistory();
    setPerformanceHistory([]);
    toast.success("Histórico local de desempenho apagado.");
  };

  const handleClearSessionHistory = async () => {
    const accepted = await confirm({
      title: "Limpar relatórios pós-partida?",
      description: "Todos os relatórios de sessões anteriores serão removidos permanentemente.",
      confirmLabel: "Limpar",
      variant: "destructive",
    });
    if (!accepted) return;
    await runAction("clear-sessions", async () => {
      await api.clearSessionHistory();
      setHistory([]);
      toast.success("Histórico de sessões apagado.");
    });
  };

  const handleAddWhitelist = () => {
    const clean = newWhitelist.trim().toLowerCase();
    if (!clean) return;
    void runAction("whitelist-add", async () => {
      const next = Array.from(new Set([...snapshot.config.user_whitelist, clean]));
      await api.updateWhitelist(next);
      setNewWhitelist("");
      await onRefresh();
      toast.success(`${clean} adicionado à whitelist.`);
    });
  };

  const handleRemoveWhitelist = (exe: string) => {
    void runAction(`whitelist-remove:${exe}`, async () => {
      const next = snapshot.config.user_whitelist.filter((w) => w !== exe);
      await api.updateWhitelist(next);
      await onRefresh();
    });
  };

  const handleAddCustomGame = () => {
    const clean = newGame.trim();
    if (!clean) return;
    void runAction("game-add", async () => {
      await api.addCustomGame(clean);
      setNewGame("");
      await onRefresh();
      toast.success(`${clean} adicionado aos jogos manuais.`);
    });
  };

  const handleRemoveCustomGame = (exe: string) => {
    void runAction(`game-remove:${exe}`, async () => {
      await api.removeCustomGame(exe);
      await onRefresh();
    });
  };

  const handleToggleStartup = (enabled: boolean) => {
    void runAction("startup-toggle", async () => {
      await api.updateConfig({ ...snapshot.config, run_at_startup: enabled });
      await onRefresh();
    });
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Header & Perfis */}
      <div
        className="card"
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div>
          <h2 className="card-title" style={{ fontSize: 17 }}>
            <Activity size={18} color="#10b981" /> GamePulse Turbo — Zero Intervenção no Jogo
          </h2>
          <p className="card-sub">
            100% compatível com Vanguard, EasyAntiCheat, BattlEye e FACEIT. Topologia:{" "}
            {snapshot.topology.summary}
          </p>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
          <button
            type="button"
            className={`btn ${snapshot.turbo_profile === "gaming" ? "btn-primary" : ""}`}
            disabled={busyKey === "profile:gaming"}
            onClick={() => handleProfileChange("gaming")}
          >
            Modo Jogo (Auto)
          </button>
          <button
            type="button"
            className={`btn ${snapshot.turbo_profile === "work_focus" ? "btn-cyan" : ""}`}
            disabled={busyKey === "profile:work_focus"}
            onClick={() => handleProfileChange("work_focus")}
            title="Reduz a interferência de atualizadores e indexadores em segundo plano durante o trabalho."
          >
            Projeto / Trabalho
          </button>
          <button
            type="button"
            className={`btn ${snapshot.turbo_profile === "passive" ? "btn-amber" : ""}`}
            disabled={busyKey === "profile:passive"}
            onClick={() => handleProfileChange("passive")}
          >
            Passivo
          </button>
        </div>
      </div>

      {/* Métricas ao vivo */}
      <div className="grid-4">
        <div className="card">
          <div className="card-title">
            <Cpu size={15} color="#38bdf8" /> CPU Total
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, marginTop: 6 }}>
            {snapshot.cpu_total_pct.toFixed(1)}%
          </div>
          <div className="card-sub">{snapshot.contained_count} processo(s) contido(s)</div>
        </div>

        <div className="card">
          <div className="card-title">
            <Gauge size={15} color="#10b981" /> Memória RAM
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, marginTop: 6 }}>
            {snapshot.ram_used_pct.toFixed(0)}%
          </div>
          <div className="card-sub">
            {snapshot.ram_used_gb.toFixed(1)} / {snapshot.ram_total_gb.toFixed(1)} GB
          </div>
        </div>

        <div className="card">
          <div className="card-title">
            <Sliders size={15} color="#f59e0b" /> GPU / VRAM
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, marginTop: 6 }}>
            {snapshot.gpu.available ? `${snapshot.gpu.utilization_pct.toFixed(0)}%` : "N/D"}
          </div>
          <div className="card-sub">
            {snapshot.gpu.available
              ? `${snapshot.gpu.temperature_c.toFixed(0)}°C • ${snapshot.gpu.vram_used_mb.toFixed(0)}/${snapshot.gpu.vram_total_mb.toFixed(0)} MB`
              : `HAGS: ${snapshot.gpu.hags_enabled ? "ON" : "OFF"}`}
          </div>
        </div>

        <div className="card">
          <div className="card-title">
            <Wifi size={15} color="#a78bfa" /> Latência / Jitter
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, marginTop: 6 }}>
            {snapshot.network.current_ping_ms != null
              ? `${snapshot.network.current_ping_ms.toFixed(1)} ms`
              : "--"}
          </div>
          <div className="card-sub">Jitter: {snapshot.network.jitter_ms.toFixed(1)} ms</div>
        </div>
      </div>

      {/* Barra de ativação manual */}
      <div
        className="card"
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 10,
        }}
      >
        <div>
          {snapshot.active_game ? (
            <span className="pill green">
              Ativo: {snapshot.active_game.exe_name} ({snapshot.active_game.elapsed_secs}s)
            </span>
          ) : (
            <span className="pill muted">Aguardando jogo (ou ative manualmente ao lado)</span>
          )}
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            className="input"
            aria-label="Rótulo da sessão manual"
            value={manualName}
            onChange={(e) => setManualName(e.target.value)}
            placeholder="Rótulo sessão manual"
          />
          <button
            type="button"
            className={`btn ${isGaming ? "btn-danger" : "btn-primary"}`}
            disabled={busyKey === "manual-toggle"}
            onClick={handleToggleManual}
          >
            {isGaming ? <Square size={14} /> : <Play size={14} />}
            {isGaming ? "Parar Game Boost" : "Ativar Modo Jogo"}
          </button>
          <button
            type="button"
            className="btn"
            disabled={busyKey === "rollback"}
            onClick={handleRollback}
            title="Restaura prioridades, energia, QoS e serviços agora"
          >
            <RotateCcw size={14} /> Rollback
          </button>
        </div>
      </div>

      {/* Sub-abas GamePulse */}
      <div role="tablist" aria-label="Seções do GamePulse" style={{ display: "flex", gap: 8 }}>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "live"}
          className={`btn ${subTab === "live" ? "btn-primary" : ""}`}
          onClick={() => setSubTab("live")}
        >
          Processos & Contenção
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "performance"}
          className={`btn ${subTab === "performance" ? "btn-primary" : ""}`}
          onClick={() => setSubTab("performance")}
        >
          Histórico de Desempenho
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "network"}
          className={`btn ${subTab === "network" ? "btn-primary" : ""}`}
          onClick={() => setSubTab("network")}
        >
          Rede & DNS Benchmark
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "history"}
          className={`btn ${subTab === "history" ? "btn-primary" : ""}`}
          onClick={() => setSubTab("history")}
        >
          Relatórios Pós-Partida
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={subTab === "rules"}
          className={`btn ${subTab === "rules" ? "btn-primary" : ""}`}
          onClick={() => setSubTab("rules")}
        >
          Regras & Whitelist
        </button>
      </div>

      {subTab === "live" && (
        <LiveProcessesTab
          processes={snapshot.processes}
          busyKey={busyKey}
          onContain={handleContain}
          onRestore={handleRestore}
        />
      )}

      {subTab === "performance" && (
        <PerformanceTab
          snapshot={snapshot}
          performanceHistory={performanceHistory}
          onClearHistory={() => void handleClearPerformanceHistory()}
        />
      )}

      {subTab === "network" && (
        <NetworkDnsTab
          network={snapshot.network}
          isElevated={snapshot.is_elevated}
          dnsResults={dnsResults}
          busyKey={busyKey}
          onRunBenchmark={handleDnsBench}
          onResetDns={handleResetDns}
          onApplyDns={handleApplyDns}
        />
      )}

      {subTab === "history" && (
        <SessionHistoryTab
          history={history}
          busyKey={busyKey}
          onClearHistory={() => void handleClearSessionHistory()}
        />
      )}

      {subTab === "rules" && (
        <RulesTab
          config={snapshot.config}
          newWhitelist={newWhitelist}
          newGame={newGame}
          busyKey={busyKey}
          onWhitelistChange={setNewWhitelist}
          onNewGameChange={setNewGame}
          onAddWhitelist={handleAddWhitelist}
          onRemoveWhitelist={handleRemoveWhitelist}
          onAddCustomGame={handleAddCustomGame}
          onRemoveCustomGame={handleRemoveCustomGame}
          onToggleStartup={handleToggleStartup}
        />
      )}
    </div>
  );
}
