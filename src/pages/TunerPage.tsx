import { Power, RefreshCw, Sliders, Zap } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api, formatBytes } from "../lib/tauri";
import type { StartupItem, SystemTweakItem, TunerOverview } from "../types";

interface TunerPageProps {
  isElevated: boolean;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export function TunerPage({ isElevated }: TunerPageProps) {
  const confirm = useConfirm();
  const toast = useToast();
  const [overview, setOverview] = useState<TunerOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      setOverview(await api.getTunerOverview());
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao carregar dados de inicialização e desempenho: ${errMsg}`);
    } finally {
      setLoading(false);
    }
  }, [toast]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const toggleStartup = async (item: StartupItem) => {
    const key = `startup:${item.id}`;
    if (busyKey !== null) return;
    setBusyKey(key);
    try {
      await api.setStartupEnabled(item.scope, item.name, !item.enabled);
      const text = `'${item.name}' ${!item.enabled ? "ativado" : "desativado"} na inicialização (via StartupApproved).`;
      setMsg(text);
      toast.success(text);
      await refresh();
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao alterar inicialização de '${item.name}': ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const toggleTweak = async (tw: SystemTweakItem) => {
    const key = `tweak:${tw.id}`;
    if (busyKey !== null) return;
    setBusyKey(key);
    try {
      const res = await api.applySystemTweak(tw.id, !tw.enabled);
      setMsg(res);
      toast.success(res);
      await refresh();
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao aplicar ajuste '${tw.title}': ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const shutdownWsl = async () => {
    if (busyKey !== null) return;
    const running = overview?.performance.wsl_running_distros ?? [];
    const detail =
      running.length > 0
        ? ` Distribuições em execução: ${running.join(", ")}. Os processos e contêineres ativos serão encerrados.`
        : "";
    const accepted = await confirm({
      title: "Encerrar WSL agora",
      description: `Encerrar o WSL para liberar memória?${detail}`,
      confirmLabel: "Encerrar WSL",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusyKey("wsl");
    try {
      const res = await api.shutdownWsl();
      setMsg(res);
      toast.success(res);
      await refresh();
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao encerrar WSL: ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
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
            <Zap size={18} color="#f59e0b" /> Acelerar & Boot — Inicialização e Tweaks Reversíveis
          </h2>
          <p className="card-sub">
            Gerenciador oficial compatível com StartupApproved do Windows (não apaga entradas) +
            otimizações seguras.
          </p>
        </div>
        <button type="button" className="btn" onClick={() => void refresh()} disabled={loading}>
          <RefreshCw size={14} /> Atualizar
        </button>
      </div>

      {msg && (
        <div className="toast-banner">
          <span>{msg}</span>
          <button
            type="button"
            className="btn"
            style={{ padding: "3px 8px" }}
            onClick={() => setMsg(null)}
          >
            OK
          </button>
        </div>
      )}

      <div className="card">
        <div className="card-title" style={{ marginBottom: 8 }}>
          <Zap size={16} color="#38bdf8" /> Uso atual e WSL
        </div>
        <div className="card-sub" style={{ marginBottom: 12 }}>
          Memória disponível: {formatBytes(overview?.performance.available_memory_bytes ?? 0)} de{" "}
          {formatBytes(overview?.performance.total_memory_bytes ?? 0)}.
          {overview?.performance.wsl_installed
            ? overview.performance.wsl_running_distros.length > 0
              ? ` WSL ativo: ${overview.performance.wsl_running_distros.join(", ")}.`
              : " WSL instalado, sem distribuições em execução."
            : " WSL não detectado."}
        </div>
        <button
          type="button"
          className="btn btn-danger"
          disabled={
            !overview?.performance.wsl_installed ||
            overview.performance.wsl_running_distros.length === 0 ||
            loading ||
            busyKey !== null
          }
          onClick={() => void shutdownWsl()}
          title="Encerra as distribuições e contêineres WSL ativos; eles iniciam novamente quando usados."
        >
          {busyKey === "wsl" ? "Encerrando WSL..." : "Encerrar WSL e liberar memória"}
        </button>
      </div>

      {/* Tweaks de Sistema */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 10 }}>
          <Sliders size={16} color="#38bdf8" /> Ajustes de Performance, GPU & SSD
        </div>
        <div className="grid-2">
          {overview?.tweaks.map((tw) => {
            const locked = tw.requires_admin && !isElevated;
            const itemBusy = busyKey === `tweak:${tw.id}`;
            return (
              <div
                key={tw.id}
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 10,
                  padding: "12px 14px",
                  background: "var(--bg-subtle)",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  gap: 12,
                }}
              >
                <div>
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <span className="pill sky">{tw.category}</span>
                    {tw.detail_badge && <span className="pill muted">{tw.detail_badge}</span>}
                    {tw.requires_reboot && <span className="pill amber">Requer Reboot</span>}
                  </div>
                  <div style={{ fontWeight: 650, marginTop: 6 }}>{tw.title}</div>
                  <div className="card-sub" style={{ marginTop: 2 }}>
                    {tw.description}
                  </div>
                </div>
                <button
                  type="button"
                  className={`btn ${tw.enabled ? "btn-primary" : ""}`}
                  disabled={locked || busyKey !== null}
                  onClick={() => void toggleTweak(tw)}
                  title={locked ? "Requer Modo Administrador" : ""}
                >
                  {locked ? "Admin" : itemBusy ? "Aplicando..." : tw.enabled ? "Ativo" : "Ativar"}
                </button>
              </div>
            );
          })}
        </div>
      </div>

      {/* Startup Manager */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 10 }}>
          <Power size={16} color="#10b981" /> Programas na Inicialização do Windows (
          {overview?.startup_items.length ?? 0})
        </div>
        <div style={{ maxHeight: 380, overflowY: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>Status</th>
                <th>Programa</th>
                <th>Impacto</th>
                <th>Escopo</th>
                <th>Ação</th>
              </tr>
            </thead>
            <tbody>
              {overview?.startup_items.map((item) => {
                const locked = item.requires_admin && !isElevated;
                const itemBusy = busyKey === `startup:${item.id}`;
                return (
                  <tr key={item.id}>
                    <td>
                      {item.enabled ? (
                        <span className="pill green">Ativo</span>
                      ) : (
                        <span className="pill muted">Desativado</span>
                      )}
                    </td>
                    <td>
                      <div style={{ fontWeight: 600 }}>{item.name}</div>
                      <div
                        className="card-sub"
                        style={{
                          maxWidth: 420,
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {item.command}
                      </div>
                    </td>
                    <td>
                      <span
                        className={`pill ${
                          item.impact === "high"
                            ? "red"
                            : item.impact === "medium"
                              ? "amber"
                              : "green"
                        }`}
                      >
                        {item.impact === "high"
                          ? "Alto"
                          : item.impact === "medium"
                            ? "Médio"
                            : "Baixo"}
                      </span>
                    </td>
                    <td className="card-sub">{item.scope}</td>
                    <td>
                      <button
                        type="button"
                        className={`btn ${item.enabled ? "btn-danger" : "btn-primary"}`}
                        style={{ padding: "4px 10px" }}
                        disabled={locked || busyKey !== null}
                        onClick={() => void toggleStartup(item)}
                      >
                        {locked
                          ? "Admin"
                          : itemBusy
                            ? "Salvando..."
                            : item.enabled
                              ? "Desativar"
                              : "Reativar"}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
