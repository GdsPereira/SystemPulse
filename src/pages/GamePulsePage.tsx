import {
  Activity,
  Cpu,
  Gauge,
  Globe,
  Play,
  RotateCcw,
  Shield,
  Sliders,
  Square,
  Wifi,
} from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/tauri";
import { loadPerformanceHistory, type PerformanceSample } from "../lib/performanceHistory";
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

function chartPoints(samples: PerformanceSample[], key: "cpu" | "ram"): string {
  if (samples.length < 2) return "";
  const width = 760;
  const height = 150;
  return samples.map((sample, index) => {
    const x = (index / (samples.length - 1)) * width;
    const y = height - (Math.max(0, Math.min(100, sample[key])) / 100) * height;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");
}

export function GamePulsePage({ snapshot, onRefresh }: GamePulsePageProps) {
  const [subTab, setSubTab] = useState<"live" | "performance" | "network" | "history" | "rules">("live");
  const [manualName, setManualName] = useState("Modo Jogo Manual");
  const [dnsResults, setDnsResults] = useState<DnsBenchmarkResult[]>([]);
  const [runningDns, setRunningDns] = useState(false);
  const [history, setHistory] = useState<SessionReport[]>([]);
  const [newWhitelist, setNewWhitelist] = useState("");
  const [newGame, setNewGame] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const [performanceHistory, setPerformanceHistory] = useState<PerformanceSample[]>(loadPerformanceHistory);

  useEffect(() => {
    if (snapshot) setPerformanceHistory(loadPerformanceHistory());
  }, [snapshot]);

  useEffect(() => {
    if (subTab === "history") {
      void api.getSessionHistory().then(setHistory);
    }
  }, [subTab]);

  if (!snapshot) {
    return <div className="card">Carregando telemetria do GamePulse Turbo...</div>;
  }

  const isGaming = snapshot.mode === "gaming";

  const handleProfileChange = async (profile: TurboProfile) => {
    await api.setTurboProfile(profile);
    await onRefresh();
  };

  const handleToggleManual = async () => {
    await api.toggleManualGameMode(!isGaming, manualName);
    await onRefresh();
  };

  const handleContain = async (pid: number) => {
    try {
      const m = await api.containProcessNow(pid);
      setMsg(m);
      await onRefresh();
    } catch (e) {
      setMsg(String(e));
    }
  };

  const handleRestore = async (pid: number) => {
    try {
      const m = await api.restoreProcessNow(pid);
      setMsg(m);
      await onRefresh();
    } catch (e) {
      setMsg(String(e));
    }
  };

  const handleDnsBench = async () => {
    setRunningDns(true);
    try {
      setDnsResults(await api.runDnsBenchmark());
    } finally {
      setRunningDns(false);
    }
  };

  const handleApplyDns = async (primary: string, secondary: string) => {
    try {
      setMsg(await api.applyDns(primary, secondary));
      await onRefresh();
    } catch (e) {
      setMsg(String(e));
    }
  };

  const exportPerformanceHistory = () => {
    const rows = [
      ["data_hora", "cpu_pct", "ram_pct", "gpu_pct", "ping_ms"],
      ...performanceHistory.map((sample) => [
        new Date(sample.at).toISOString(), sample.cpu.toFixed(1), sample.ram.toFixed(1),
        sample.gpu == null ? "" : sample.gpu.toFixed(1), sample.ping == null ? "" : sample.ping.toFixed(1),
      ]),
    ];
    const csv = "\uFEFF" + rows.map((row) => row.join(";")).join("\r\n");
    const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = `systempulse-desempenho-${new Date().toISOString().slice(0, 10)}.csv`;
    link.click();
    URL.revokeObjectURL(url);
  };

  const clearPerformanceHistory = () => {
    if (!window.confirm("Apagar o histórico local de desempenho deste computador?")) return;
    setPerformanceHistory([]);
    try { localStorage.removeItem("systempulse.performance.history.v1"); } catch { /* storage can be unavailable */ }
  };

  const handleAddWhitelist = async () => {
    const clean = newWhitelist.trim().toLowerCase();
    if (!clean) return;
    const next = Array.from(new Set([...snapshot.config.user_whitelist, clean]));
    await api.updateWhitelist(next);
    setNewWhitelist("");
    await onRefresh();
  };

  const handleRemoveWhitelist = async (exe: string) => {
    const next = snapshot.config.user_whitelist.filter((w) => w !== exe);
    await api.updateWhitelist(next);
    await onRefresh();
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      {/* Header & Perfis */}
      <div className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2 className="card-title" style={{ fontSize: 17 }}>
            <Activity size={18} color="#10b981" /> GamePulse Turbo — Zero Intervenção no Jogo
          </h2>
          <p className="card-sub">
            100% compatível com Vanguard, EasyAntiCheat, BattlEye e FACEIT. Topologia: {snapshot.topology.summary}
          </p>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
          <button
            className={`btn ${snapshot.turbo_profile === "gaming" ? "btn-primary" : ""}`}
            onClick={() => handleProfileChange("gaming")}
          >
            Modo Jogo (Auto)
          </button>
          <button
            className={`btn ${snapshot.turbo_profile === "work_focus" ? "btn-cyan" : ""}`}
            onClick={() => handleProfileChange("work_focus")}
            title="Reduz a interferência de atualizadores e indexadores em segundo plano durante o trabalho."
          >
            Projeto / Trabalho
          </button>
          <button
            className={`btn ${snapshot.turbo_profile === "passive" ? "btn-amber" : ""}`}
            onClick={() => handleProfileChange("passive")}
          >
            Passivo
          </button>
        </div>
      </div>

      {msg && (
        <div className="toast-banner">
          <span>{msg}</span>
          <button className="btn" style={{ padding: "3px 8px" }} onClick={() => setMsg(null)}>
            OK
          </button>
        </div>
      )}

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
      <div className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 10 }}>
        <div>
          {snapshot.active_game ? (
            <span className="pill green">
              Ativo: {snapshot.active_game.exe_name} ({snapshot.active_game.elapsed_secs}s)
            </span>
          ) : (
            <span className="pill muted">
              Aguardando jogo (ou ative manualmente ao lado)
            </span>
          )}
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            className="input"
            value={manualName}
            onChange={(e) => setManualName(e.target.value)}
            placeholder="Rótulo sessão manual"
          />
          <button
            className={`btn ${isGaming ? "btn-danger" : "btn-primary"}`}
            onClick={handleToggleManual}
          >
            {isGaming ? <Square size={14} /> : <Play size={14} />}
            {isGaming ? "Parar Game Boost" : "Ativar Modo Jogo"}
          </button>
          <button
            className="btn"
            onClick={() => void api.triggerFullRollback().then(onRefresh)}
            title="Restaura prioridades, energia, QoS e serviços agora"
          >
            <RotateCcw size={14} /> Rollback
          </button>
        </div>
      </div>

      {/* Sub-abas GamePulse */}
      <div style={{ display: "flex", gap: 8 }}>
        <button className={`btn ${subTab === "live" ? "btn-primary" : ""}`} onClick={() => setSubTab("live")}>
          Processos & Contenção
        </button>
        <button className={`btn ${subTab === "performance" ? "btn-primary" : ""}`} onClick={() => setSubTab("performance")}>
          Histórico de Desempenho
        </button>
        <button className={`btn ${subTab === "network" ? "btn-primary" : ""}`} onClick={() => setSubTab("network")}>
          Rede & DNS Benchmark
        </button>
        <button className={`btn ${subTab === "history" ? "btn-primary" : ""}`} onClick={() => setSubTab("history")}>
          Relatórios Pós-Partida
        </button>
        <button className={`btn ${subTab === "rules" ? "btn-primary" : ""}`} onClick={() => setSubTab("rules")}>
          Regras & Whitelist
        </button>
      </div>

      {subTab === "performance" && (
        <div className="grid-2">
          <div className="card performance-history-card">
            <div className="performance-heading">
              <div><div className="card-title"><Activity size={15} color="#71cdb0" /> Uso do sistema</div>
                <p className="card-sub">Amostras a cada 30 s · retenção local de até 24 h · sem envio pela rede</p></div>
              <div className="performance-actions">
                <button className="btn" onClick={exportPerformanceHistory} disabled={!performanceHistory.length}>Exportar CSV</button>
                <button className="btn btn-danger" onClick={clearPerformanceHistory} disabled={!performanceHistory.length}>Limpar</button>
              </div>
            </div>
            {performanceHistory.length < 2 ? (
              <div className="empty-state">
                <div className="empty-state-icon"><Activity size={21} /></div>
                <strong>Coletando histórico</strong>
                <span>Deixe esta tela aberta por pelo menos 30 segundos para começar a comparar as medições.</span>
              </div>
            ) : (
              <>
                <div className="performance-chart-legend"><span><i className="legend-cpu" /> CPU</span><span><i className="legend-ram" /> RAM</span></div>
                <div className="performance-chart-wrap">
                  <div className="performance-y-labels"><span>100%</span><span>50%</span><span>0%</span></div>
                  <svg className="performance-chart" viewBox="0 0 760 150" preserveAspectRatio="none" role="img" aria-label="Histórico de uso de CPU e RAM">
                    <line x1="0" y1="0" x2="760" y2="0" />
                    <line x1="0" y1="75" x2="760" y2="75" />
                    <line x1="0" y1="150" x2="760" y2="150" />
                    <polyline className="chart-cpu" points={chartPoints(performanceHistory.slice(-60), "cpu")} />
                    <polyline className="chart-ram" points={chartPoints(performanceHistory.slice(-60), "ram")} />
                  </svg>
                </div>
                <div className="performance-chart-labels"><span>{new Date(performanceHistory.slice(-60)[0].at).toLocaleTimeString()}</span><span>Agora</span></div>
                <div className="performance-summary">
                  <span>GPU atual <strong>{snapshot.gpu.available ? `${snapshot.gpu.utilization_pct.toFixed(0)}%` : "Sem leitura"}</strong></span>
                  <span>Ping atual <strong>{snapshot.network.current_ping_ms == null ? "Sem leitura" : `${snapshot.network.current_ping_ms.toFixed(1)} ms`}</strong></span>
                  <span>Amostras <strong>{performanceHistory.length}</strong></span>
                </div>
              </>
            )}
          </div>
          <div className="card performance-process-card">
            <div className="card-title"><Cpu size={15} color="#78c3df" /> Maior consumo neste momento</div>
            <p className="card-sub">Valores instantâneos, ordenados pelo uso de CPU.</p>
            <div className="performance-process-list">
              {[...snapshot.processes].sort((a, b) => b.cpu_pct - a.cpu_pct).slice(0, 8).map((process) => (
                <div className="performance-process-row" key={process.pid}>
                  <span className="performance-process-name" title={process.exe_name}>{process.exe_name}<small>PID {process.pid}</small></span>
                  <span>{process.cpu_pct.toFixed(1)}%<small>CPU</small></span>
                  <span>{process.memory_mb.toFixed(0)} MB<small>RAM</small></span>
                </div>
              ))}
              {!snapshot.processes.length && <div className="empty-state"><span>Nenhum processo disponível para exibir.</span></div>}
            </div>
          </div>
        </div>
      )}

      {subTab === "live" && (
        <div className="card" style={{ maxHeight: 380, overflowY: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>Processo</th>
                <th>CPU</th>
                <th>RAM</th>
                <th>Impacto</th>
                <th>Estado</th>
                <th>Ação</th>
              </tr>
            </thead>
            <tbody>
              {snapshot.processes.slice(0, 25).map((p) => (
                <tr key={p.pid}>
                  <td>
                    <div style={{ fontWeight: 600 }}>{p.exe_name}</div>
                    <div className="card-sub">PID {p.pid}</div>
                  </td>
                  <td>{p.cpu_pct.toFixed(1)}%</td>
                  <td>{p.memory_mb.toFixed(0)} MB</td>
                  <td>
                    <span
                      className={`pill ${
                        p.impact_score >= 25
                          ? "red"
                          : p.impact_score >= 12
                            ? "amber"
                            : "muted"
                      }`}
                    >
                      {p.impact_score.toFixed(1)}
                    </span>
                  </td>
                  <td>
                    {p.containment === "protected" && <span className="pill sky">Protegido</span>}
                    {p.containment === "contained" && <span className="pill green">Contido (E-Cores)</span>}
                    {p.containment === "ram_trimmed" && <span className="pill amber">RAM Trim</span>}
                    {p.containment === "normal" && <span className="pill muted">Normal</span>}
                  </td>
                  <td>
                    {p.containment === "contained" ? (
                      <button className="btn" style={{ padding: "4px 8px" }} onClick={() => handleRestore(p.pid)}>
                        Restaurar
                      </button>
                    ) : p.containment !== "protected" ? (
                      <button className="btn btn-amber" style={{ padding: "4px 8px" }} onClick={() => handleContain(p.pid)}>
                        Conter
                      </button>
                    ) : (
                      <span className="card-sub">Intocável</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {subTab === "network" && (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 10 }}>
            <div>
              <div className="card-title">
                <Globe size={15} color="#38bdf8" /> DNS Ativo: {snapshot.network.active_dns.join(", ") || "DHCP / Automático"}
              </div>
              <div className="card-sub">
                MMCSS: {snapshot.network.mmcss_active ? "Ativo" : "Padrão"} • QoS DSCP 46: {snapshot.network.qos_active ? "Ativo" : "Inativo"}
              </div>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button className="btn btn-cyan" onClick={handleDnsBench} disabled={runningDns}>
                {runningDns ? "Testando..." : "Testar DNS (Ping/Jitter)"}
              </button>
              <button
                className="btn"
                onClick={() => void api.resetDns().then((m) => { setMsg(m); return onRefresh(); })}
              >
                Restaurar DNS DHCP
              </button>
            </div>
          </div>

          {dnsResults.length > 0 && (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Provedor</th>
                  <th>Primário / Secundário</th>
                  <th>Média</th>
                  <th>Mínimo</th>
                  <th>Perda</th>
                  <th>Aplicar</th>
                </tr>
              </thead>
              <tbody>
                {dnsResults.map((d) => (
                  <tr key={d.provider}>
                    <td style={{ fontWeight: 700 }}>{d.provider}</td>
                    <td className="card-sub">
                      {d.primary} / {d.secondary}
                    </td>
                    <td>{d.avg_ms != null ? `${d.avg_ms.toFixed(1)} ms` : "Timeout"}</td>
                    <td>{d.min_ms != null ? `${d.min_ms.toFixed(1)} ms` : "-"}</td>
                    <td>{d.loss_pct.toFixed(0)}%</td>
                    <td>
                      <button
                        className="btn btn-primary"
                        style={{ padding: "4px 10px" }}
                        disabled={!snapshot.is_elevated}
                        onClick={() => handleApplyDns(d.primary, d.secondary)}
                      >
                        {snapshot.is_elevated ? "Usar" : "Admin"}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {subTab === "history" && (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span className="card-title">Sessões Anteriores ({history.length})</span>
            <button
              className="btn btn-danger"
              onClick={() => void api.clearSessionHistory().then(() => setHistory([]))}
            >
              Limpar Histórico
            </button>
          </div>
          {history.length === 0 ? (
            <p className="card-sub">Nenhuma sessão encerrada ainda.</p>
          ) : (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Jogo</th>
                  <th>Duração</th>
                  <th>Pico RAM</th>
                  <th>Ping Médio</th>
                  <th>Contenções</th>
                  <th>Maior Vilão</th>
                </tr>
              </thead>
              <tbody>
                {history.map((h) => (
                  <tr key={h.id}>
                    <td style={{ fontWeight: 600 }}>{h.game_name}</td>
                    <td>{h.duration_secs}s</td>
                    <td>{h.peak_ram_pct.toFixed(0)}%</td>
                    <td>{h.avg_ping_ms != null ? `${h.avg_ping_ms.toFixed(1)} ms` : "-"}</td>
                    <td>{h.total_contained_actions}</td>
                    <td className="card-sub">{h.top_villains[0]?.exe_name ?? "-"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {subTab === "rules" && (
        <div className="grid-2">
          <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="card-title">
              <Shield size={15} color="#10b981" /> Whitelist (Nunca Conter)
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="input"
                style={{ flex: 1 }}
                placeholder="ex: spotify.exe"
                value={newWhitelist}
                onChange={(e) => setNewWhitelist(e.target.value)}
              />
              <button className="btn btn-primary" onClick={handleAddWhitelist}>
                Adicionar
              </button>
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {snapshot.config.user_whitelist.map((w) => (
                <button
                  key={w}
                  className="pill green"
                  style={{ cursor: "pointer" }}
                  onClick={() => handleRemoveWhitelist(w)}
                  title="Clique para remover"
                >
                  {w} ×
                </button>
              ))}
            </div>
          </div>

          <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="card-title">Jogos Manuais & Autostart</div>
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="input"
                style={{ flex: 1 }}
                placeholder="ex: meujogo.exe"
                value={newGame}
                onChange={(e) => setNewGame(e.target.value)}
              />
              <button
                className="btn btn-cyan"
                onClick={async () => {
                  try {
                    await api.addCustomGame(newGame);
                    setNewGame("");
                    await onRefresh();
                  } catch (e) {
                    setMsg(String(e));
                  }
                }}
              >
                Adicionar Jogo
              </button>
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {snapshot.config.custom_games.map((g) => (
                <button
                  key={g}
                  className="pill sky"
                  style={{ cursor: "pointer" }}
                  onClick={() => void api.removeCustomGame(g).then(onRefresh)}
                >
                  {g} ×
                </button>
              ))}
            </div>
            <label style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 6, cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={snapshot.config.run_at_startup}
                onChange={(e) =>
                  void api
                    .updateConfig({ ...snapshot.config, run_at_startup: e.target.checked })
                    .then(onRefresh)
                }
              />
              Iniciar SystemPulse minimizado na bandeja com o Windows
            </label>
          </div>
        </div>
      )}
    </div>
  );
}
