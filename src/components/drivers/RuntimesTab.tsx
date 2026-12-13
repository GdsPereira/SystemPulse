import type { RuntimeItem } from "../../types";

interface RuntimesTabProps {
  runtimes: RuntimeItem[];
  installingRuntimeId: string | null;
  onInstallRuntime: (wingetId: string) => void;
}

export function RuntimesTab({
  runtimes,
  installingRuntimeId,
  onInstallRuntime,
}: RuntimesTabProps) {
  return (
    <div className="card" role="tabpanel" aria-label="Game Runtimes">
      <table className="data-table">
        <thead>
          <tr>
            <th>Componente Gamer</th>
            <th>Status</th>
            <th>Versão</th>
            <th>Finalidade</th>
            <th>Ação</th>
          </tr>
        </thead>
        <tbody>
          {runtimes.map((rt) => {
            const busy = installingRuntimeId === rt.winget_id;
            return (
              <tr key={rt.id}>
                <td style={{ fontWeight: 600 }}>{rt.name}</td>
                <td>
                  {rt.installed ? (
                    <span className="pill green">Instalado</span>
                  ) : (
                    <span className="pill red">Ausente</span>
                  )}
                </td>
                <td className="card-sub">{rt.version ?? "Não detectado"}</td>
                <td className="card-sub">{rt.description}</td>
                <td>
                  <button
                    type="button"
                    className={`btn ${rt.installed ? "" : "btn-primary"}`}
                    style={{ padding: "5px 10px" }}
                    disabled={busy}
                    onClick={() => onInstallRuntime(rt.winget_id)}
                  >
                    {busy
                      ? "Executando..."
                      : rt.installed
                        ? "Verificar/Atualizar"
                        : "Instalar via Winget"}
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
