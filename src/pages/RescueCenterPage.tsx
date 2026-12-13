import {
  ArchiveRestore,
  LifeBuoy,
  PlusCircle,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api, formatBytes } from "../lib/tauri";
import type { ChangeRecord, RescueOverview } from "../types";

interface RescueCenterPageProps {
  isElevated: boolean;
  onAfterRollback: () => Promise<void>;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export function RescueCenterPage({ isElevated, onAfterRollback }: RescueCenterPageProps) {
  const confirm = useConfirm();
  const toast = useToast();
  const [overview, setOverview] = useState<RescueOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [history, setHistory] = useState<ChangeRecord[]>([]);
  const [monthlyMaintenance, setMonthlyMaintenance] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [overviewRes, historyRes, maintenanceRes] = await Promise.allSettled([
        api.getRescueOverview(),
        api.getChangeHistory(),
        api.getMonthlyMaintenance(),
      ]);

      const errors: string[] = [];

      if (overviewRes.status === "fulfilled") {
        setOverview(overviewRes.value);
      } else {
        errors.push(`Backups/resgate: ${errorMessage(overviewRes.reason)}`);
      }

      if (historyRes.status === "fulfilled") {
        setHistory(historyRes.value);
      } else {
        errors.push(`Histórico: ${errorMessage(historyRes.reason)}`);
      }

      if (maintenanceRes.status === "fulfilled") {
        setMonthlyMaintenance(maintenanceRes.value);
      } else {
        errors.push(`Manutenção mensal: ${errorMessage(maintenanceRes.reason)}`);
      }

      if (errors.length > 0) {
        toast.error(`Falha parcial ao carregar Centro de Resgate — ${errors.join(" | ")}`);
      }
    } finally {
      setLoading(false);
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleCreateRp = async () => {
    if (!isElevated || busyKey !== null) return;
    setBusyKey("create-rp");
    try {
      const res = await api.createRestorePoint("SystemPulse — Ponto Manual");
      setMsg(res.message);
      toast.success(res.message);
      await load();
    } catch (err) {
      const errMsg = errorMessage(err);
      setMsg(errMsg);
      toast.error(`Falha ao criar Ponto de Restauração: ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const handleFullRollback = async () => {
    if (busyKey !== null) return;
    const accepted = await confirm({
      title: "Confirmar Rollback de Runtime",
      description:
        "Reverter todas as alterações de runtime ativas (GamePulse, plano de energia, QoS e DNS) para o estado original?",
      confirmLabel: "Executar Rollback",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusyKey("rollback-runtime");
    try {
      await api.triggerFullRollback();
      await onAfterRollback();
      await load();
      const text = "Rollback de runtime (GamePulse / Energia / QoS / DNS) executado.";
      setMsg(text);
      toast.success(text);
    } catch (err) {
      const errMsg = errorMessage(err);
      setMsg(errMsg);
      toast.error(`Falha no rollback de runtime: ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const handleMonthlyMaintenance = async () => {
    if (busyKey !== null) return;
    const enable = !monthlyMaintenance;
    const accepted = await confirm({
      title: enable ? "Agendar manutenção mensal" : "Desativar manutenção mensal",
      description: enable
        ? "Ela será executada no dia 1 às 03:00, somente com sua sessão aberta, e removerá temporários do usuário com mais de sete dias."
        : "Remover a tarefa de manutenção mensal do Agendador do Windows?",
      confirmLabel: enable ? "Agendar" : "Desativar",
      cancelLabel: "Cancelar",
      variant: enable ? "default" : "destructive",
    });
    if (!accepted) return;

    setBusyKey("monthly-maintenance");
    try {
      const result = await api.setMonthlyMaintenance(enable);
      setMsg(result);
      setMonthlyMaintenance(enable);
      toast.success(result);
    } catch (error) {
      const errMsg = errorMessage(error);
      setMsg(errMsg);
      toast.error(`Falha ao atualizar manutenção mensal: ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const handleRestoreDriver = async (id: string, deviceName: string) => {
    if (!isElevated || busyKey !== null) return;
    const accepted = await confirm({
      title: "Reinstalar backup de driver",
      description: `Restaurar o backup exportado do driver "${deviceName}"? Esta operação altera o driver instalado no Windows.`,
      confirmLabel: "Reinstalar",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusyKey(`driver:${id}`);
    try {
      const result = await api.restoreDriverBackup(id);
      setMsg(result);
      toast.success(result);
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao restaurar driver: ${errMsg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const handleRestoreRegistry = async (id: string, label: string) => {
    if (busyKey !== null) return;
    const accepted = await confirm({
      title: "Restaurar backup de registro (.reg)",
      description: `Importar o backup "${label}" de volta para o Registro do Windows? Chaves existentes podem ser sobrescritas.`,
      confirmLabel: "Restaurar .reg",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusyKey(`registry:${id}`);
    try {
      const result = await api.restoreRegistryBackup(id);
      setMsg(result);
      toast.success(result);
    } catch (e) {
      const errMsg = errorMessage(e);
      setMsg(errMsg);
      toast.error(`Falha ao restaurar registro: ${errMsg}`);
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
            <LifeBuoy size={18} color="#10b981" /> Centro de Resgate & Rollback Unificado
          </h2>
          <p className="card-sub">
            Pontos de Restauração, pacotes .INF exportados, backups .reg e snapshot transacional (
            {overview?.snapshot_path ?? "..."}).
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={() => void load()} disabled={loading}>
            <RefreshCw size={14} /> Atualizar
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={!isElevated || busyKey !== null}
            onClick={() => void handleCreateRp()}
          >
            <PlusCircle size={14} />
            {busyKey === "create-rp"
              ? "Criando..."
              : isElevated
                ? "Criar Ponto de Restauração"
                : "Ponto (Admin)"}
          </button>
          <button
            type="button"
            className="btn btn-amber"
            disabled={busyKey !== null}
            onClick={() => void handleFullRollback()}
          >
            <RotateCcw size={14} />{" "}
            {busyKey === "rollback-runtime" ? "Revertendo..." : "Rollback Runtime"}
          </button>
        </div>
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

      <section className="card">
        <h3 className="card-title">Manutenção mensal opcional</h3>
        <p className="card-sub">
          Executa só a limpeza de temporários desta conta com mais de sete dias. Não instala
          atualizações, altera ajustes, esvazia a Lixeira ou repara o Windows. A tarefa roda apenas
          quando sua sessão estiver aberta.
        </p>
        <button
          type="button"
          className={monthlyMaintenance ? "btn btn-amber" : "btn btn-primary"}
          disabled={busyKey !== null}
          onClick={() => void handleMonthlyMaintenance()}
        >
          {busyKey === "monthly-maintenance"
            ? "Salvando..."
            : monthlyMaintenance
              ? "Desativar manutenção mensal"
              : "Agendar manutenção mensal"}
        </button>
      </section>

      <section className="card">
        <h3 className="card-title">Histórico de alterações deste aplicativo</h3>
        <p className="card-sub">
          Registros locais das ações do SystemPulse. A limpeza de arquivos não pode ser desfeita
          pelo aplicativo.
        </p>
        {history.length === 0 ? (
          <p className="card-sub">Nenhuma alteração registrada ainda.</p>
        ) : (
          <div className="data-table-wrap">
            <table className="data-table">
              <thead>
                <tr>
                  <th>Quando</th>
                  <th>Ação</th>
                  <th>Resultado</th>
                  <th>Reversão</th>
                </tr>
              </thead>
              <tbody>
                {history.slice(0, 100).map((entry) => (
                  <tr key={entry.id}>
                    <td>{new Date(entry.timestamp).toLocaleString()}</td>
                    <td>{entry.action}</td>
                    <td>{entry.summary}</td>
                    <td>
                      {entry.reversible
                        ? (entry.rollback_hint ?? "Disponível")
                        : "Sem desfazer automático"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Backups de Drivers */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 8 }}>
          <ArchiveRestore size={16} color="#38bdf8" /> Backups de Drivers Exportados (
          {overview?.driver_backups.length ?? 0})
        </div>
        {!overview || overview.driver_backups.length === 0 ? (
          <p className="card-sub">
            Nenhum backup de driver exportado ainda. Exporte qualquer driver OEM na aba Drivers &
            Runtimes.
          </p>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>Dispositivo</th>
                <th>INF</th>
                <th>Versão</th>
                <th>Data</th>
                <th>Restaurar</th>
              </tr>
            </thead>
            <tbody>
              {overview.driver_backups.map((b) => (
                <tr key={b.id}>
                  <td style={{ fontWeight: 600 }}>{b.device_name}</td>
                  <td>
                    <span className="pill sky">{b.inf_name}</span>
                  </td>
                  <td className="card-sub">{b.driver_version || "-"}</td>
                  <td className="card-sub">{b.created_at.slice(0, 19).replace("T", " ")}</td>
                  <td>
                    <button
                      type="button"
                      className="btn btn-amber"
                      style={{ padding: "4px 10px" }}
                      disabled={!isElevated || busyKey !== null}
                      onClick={() => void handleRestoreDriver(b.id, b.device_name)}
                    >
                      {!isElevated
                        ? "Admin"
                        : busyKey === `driver:${b.id}`
                          ? "Restaurando..."
                          : "Reinstalar Backup"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Backups de Registro */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 8 }}>
          <ShieldCheck size={16} color="#10b981" /> Backups de Registro (.reg) (
          {overview?.registry_backups.length ?? 0})
        </div>
        {!overview || overview.registry_backups.length === 0 ? (
          <p className="card-sub">
            Backups `.reg` são gerados automaticamente antes de limpar entradas órfãs ou alterar
            chaves do sistema.
          </p>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>Rótulo</th>
                <th>Chave Original</th>
                <th>Tamanho</th>
                <th>Criado em</th>
                <th>Ação</th>
              </tr>
            </thead>
            <tbody>
              {overview.registry_backups.map((r) => (
                <tr key={r.id}>
                  <td style={{ fontWeight: 600 }}>{r.label}</td>
                  <td className="card-sub">{r.source_key}</td>
                  <td>{formatBytes(r.size_bytes)}</td>
                  <td className="card-sub">{r.created_at.slice(0, 19).replace("T", " ")}</td>
                  <td>
                    <button
                      type="button"
                      className="btn btn-primary"
                      style={{ padding: "4px 10px" }}
                      disabled={busyKey !== null}
                      onClick={() => void handleRestoreRegistry(r.id, r.label)}
                    >
                      {busyKey === `registry:${r.id}` ? "Restaurando..." : "Restaurar .reg"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Pontos de Restauração */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 8 }}>
          Pontos de Restauração do Windows ({overview?.restore_points.length ?? 0})
        </div>
        {!isElevated ? (
          <p className="card-sub">
            Eleve para Administrador para listar ou criar Pontos de Restauração do Windows.
          </p>
        ) : !overview || overview.restore_points.length === 0 ? (
          <p className="card-sub">
            Nenhum Ponto de Restauração listado ou Proteção do Sistema desativada no Windows.
          </p>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>#</th>
                <th>Descrição</th>
                <th>Tipo</th>
              </tr>
            </thead>
            <tbody>
              {overview.restore_points.map((rp) => (
                <tr key={rp.sequence_number}>
                  <td>{rp.sequence_number}</td>
                  <td style={{ fontWeight: 600 }}>{rp.description}</td>
                  <td className="card-sub">{rp.restore_point_type}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
