import type { ProcessMetric } from "../../types";

interface LiveProcessesTabProps {
  processes: ProcessMetric[];
  busyKey: string | null;
  onContain: (pid: number) => void;
  onRestore: (pid: number) => void;
}

export function LiveProcessesTab({
  processes,
  busyKey,
  onContain,
  onRestore,
}: LiveProcessesTabProps) {
  return (
    <div
      className="card"
      role="tabpanel"
      aria-label="Processos e Contenção"
      style={{ maxHeight: 380, overflowY: "auto" }}
    >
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
          {processes.slice(0, 25).map((p) => {
            const restoring = busyKey === `restore:${p.pid}`;
            const containing = busyKey === `contain:${p.pid}`;
            return (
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
                  {p.containment === "contained" && (
                    <span className="pill green">Contido (E-Cores)</span>
                  )}
                  {p.containment === "ram_trimmed" && (
                    <span className="pill amber">RAM Trim</span>
                  )}
                  {p.containment === "normal" && <span className="pill muted">Normal</span>}
                </td>
                <td>
                  {p.containment === "contained" ? (
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "4px 8px" }}
                      disabled={restoring}
                      onClick={() => onRestore(p.pid)}
                    >
                      {restoring ? "Restaurando..." : "Restaurar"}
                    </button>
                  ) : p.containment !== "protected" ? (
                    <button
                      type="button"
                      className="btn btn-amber"
                      style={{ padding: "4px 8px" }}
                      disabled={containing}
                      onClick={() => onContain(p.pid)}
                    >
                      {containing ? "Contendo..." : "Conter"}
                    </button>
                  ) : (
                    <span className="card-sub">Intocável</span>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
