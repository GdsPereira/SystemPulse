import type { SessionReport } from "../../types";

interface SessionHistoryTabProps {
  history: SessionReport[];
  busyKey: string | null;
  onClearHistory: () => void;
}

export function SessionHistoryTab({
  history,
  busyKey,
  onClearHistory,
}: SessionHistoryTabProps) {
  const clearing = busyKey === "clear-sessions";

  return (
    <div
      className="card"
      role="tabpanel"
      aria-label="Relatórios Pós-Partida"
      style={{ display: "flex", flexDirection: "column", gap: 10 }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <span className="card-title">Sessões Anteriores ({history.length})</span>
        <button
          type="button"
          className="btn btn-danger"
          disabled={clearing || history.length === 0}
          onClick={onClearHistory}
        >
          {clearing ? "Limpando..." : "Limpar Histórico"}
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
  );
}
