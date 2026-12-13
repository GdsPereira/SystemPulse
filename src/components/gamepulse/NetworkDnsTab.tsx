import { Globe } from "lucide-react";
import type { DnsBenchmarkResult, NetworkTelemetry } from "../../types";

interface NetworkDnsTabProps {
  network: NetworkTelemetry;
  isElevated: boolean;
  dnsResults: DnsBenchmarkResult[];
  busyKey: string | null;
  onRunBenchmark: () => void;
  onResetDns: () => void;
  onApplyDns: (primary: string, secondary: string) => void;
}

export function NetworkDnsTab({
  network,
  isElevated,
  dnsResults,
  busyKey,
  onRunBenchmark,
  onResetDns,
  onApplyDns,
}: NetworkDnsTabProps) {
  const runningDns = busyKey === "dns-bench";
  const resettingDns = busyKey === "dns-reset";

  return (
    <div
      className="card"
      role="tabpanel"
      aria-label="Rede e DNS Benchmark"
      style={{ display: "flex", flexDirection: "column", gap: 12 }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 10,
        }}
      >
        <div>
          <div className="card-title">
            <Globe size={15} color="#38bdf8" /> DNS Ativo:{" "}
            {network.active_dns.join(", ") || "DHCP / Automático"}
          </div>
          <div className="card-sub">
            MMCSS: {network.mmcss_active ? "Ativo" : "Padrão"} • QoS DSCP 46:{" "}
            {network.qos_active ? "Ativo" : "Inativo"}
          </div>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            type="button"
            className="btn btn-cyan"
            onClick={onRunBenchmark}
            disabled={runningDns}
          >
            {runningDns ? "Testando..." : "Testar DNS (Ping/Jitter)"}
          </button>
          <button type="button" className="btn" onClick={onResetDns} disabled={resettingDns}>
            {resettingDns ? "Restaurando..." : "Restaurar DNS DHCP"}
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
            {dnsResults.map((d) => {
              const applying = busyKey === `dns-apply:${d.primary}`;
              return (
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
                      type="button"
                      className="btn btn-primary"
                      style={{ padding: "4px 10px" }}
                      disabled={!isElevated || applying}
                      onClick={() => onApplyDns(d.primary, d.secondary)}
                    >
                      {applying ? "Aplicando..." : isElevated ? "Usar" : "Admin"}
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
