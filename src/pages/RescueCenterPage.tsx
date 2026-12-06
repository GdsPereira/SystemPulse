import { ArchiveRestore, LifeBuoy, PlusCircle, RefreshCw, RotateCcw, ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { api, formatBytes } from "../lib/tauri";
import type { RescueOverview } from "../types";

interface RescueCenterPageProps {
  isElevated: boolean;
  onAfterRollback: () => Promise<void>;
}

export function RescueCenterPage({ isElevated, onAfterRollback }: RescueCenterPageProps) {
  const [overview, setOverview] = useState<RescueOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [creatingRp, setCreatingRp] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      setOverview(await api.getRescueOverview());
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const handleCreateRp = async () => {
    setCreatingRp(true);
    try {
      const res = await api.createRestorePoint("SystemPulse — Ponto Manual");
      setMsg(res.message);
      await load();
    } finally {
      setCreatingRp(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2 className="card-title" style={{ fontSize: 17 }}>
            <LifeBuoy size={18} color="#10b981" /> Centro de Resgate & Rollback Unificado
          </h2>
          <p className="card-sub">
            Pontos de Restauração, pacotes .INF exportados, backups .reg e snapshot transacional ({overview?.snapshot_path ?? "..."}).
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn" onClick={load} disabled={loading}>
            <RefreshCw size={14} /> Atualizar
          </button>
          <button
            className="btn btn-primary"
            disabled={!isElevated || creatingRp}
            onClick={handleCreateRp}
          >
            <PlusCircle size={14} />
            {creatingRp ? "Criando..." : isElevated ? "Criar Ponto de Restauração" : "Ponto (Admin)"}
          </button>
          <button
            className="btn btn-amber"
            onClick={async () => {
              await api.triggerFullRollback();
              await onAfterRollback();
              await load();
              setMsg("Rollback de runtime (GamePulse / Energia / QoS / DNS) executado.");
            }}
          >
            <RotateCcw size={14} /> Rollback Runtime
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

      {/* Backups de Drivers */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 8 }}>
          <ArchiveRestore size={16} color="#38bdf8" /> Backups de Drivers Exportados ({overview?.driver_backups.length ?? 0})
        </div>
        {!overview || overview.driver_backups.length === 0 ? (
          <p className="card-sub">
            Nenhum backup de driver exportado ainda. Exporte qualquer driver OEM na aba Drivers & Runtimes.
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
                      className="btn btn-amber"
                      style={{ padding: "4px 10px" }}
                      disabled={!isElevated}
                      onClick={async () => {
                        try {
                          setMsg(await api.restoreDriverBackup(b.id));
                        } catch (e) {
                          setMsg(String(e));
                        }
                      }}
                    >
                      {isElevated ? "Reinstalar Backup" : "Admin"}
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
          <ShieldCheck size={16} color="#10b981" /> Backups de Registro (.reg) ({overview?.registry_backups.length ?? 0})
        </div>
        {!overview || overview.registry_backups.length === 0 ? (
          <p className="card-sub">
            Backups `.reg` são gerados automaticamente antes de limpar entradas órfãs ou alterar chaves do sistema.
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
                      className="btn btn-primary"
                      style={{ padding: "4px 10px" }}
                      onClick={async () => {
                        try {
                          setMsg(await api.restoreRegistryBackup(r.id));
                        } catch (e) {
                          setMsg(String(e));
                        }
                      }}
                    >
                      Restaurar .reg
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
          <p className="card-sub">Eleve para Administrador para listar ou criar Pontos de Restauração do Windows.</p>
        ) : !overview || overview.restore_points.length === 0 ? (
          <p className="card-sub">Nenhum Ponto de Restauração listado ou Proteção do Sistema desativada no Windows.</p>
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
