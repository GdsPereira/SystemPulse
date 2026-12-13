import { Activity, Cpu } from "lucide-react";
import { useMemo } from "react";
import { downloadTextFile } from "../../lib/exportFile";
import type { PerformanceSample } from "../../lib/performanceHistory";
import type { DashboardSnapshot } from "../../types";

interface PerformanceTabProps {
  snapshot: DashboardSnapshot;
  performanceHistory: PerformanceSample[];
  onClearHistory: () => void;
}

function chartPoints(samples: PerformanceSample[], key: "cpu" | "ram"): string {
  if (samples.length < 2) return "";
  const width = 760;
  const height = 150;
  return samples
    .map((sample, index) => {
      const x = (index / (samples.length - 1)) * width;
      const y = height - (Math.max(0, Math.min(100, sample[key])) / 100) * height;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

export function PerformanceTab({
  snapshot,
  performanceHistory,
  onClearHistory,
}: PerformanceTabProps) {
  const recentSamples = useMemo(() => performanceHistory.slice(-60), [performanceHistory]);
  const cpuPoints = useMemo(() => chartPoints(recentSamples, "cpu"), [recentSamples]);
  const ramPoints = useMemo(() => chartPoints(recentSamples, "ram"), [recentSamples]);
  const topProcesses = useMemo(
    () => [...snapshot.processes].sort((a, b) => b.cpu_pct - a.cpu_pct).slice(0, 8),
    [snapshot.processes],
  );

  const handleExportCsv = () => {
    const rows = [
      ["data_hora", "cpu_pct", "ram_pct", "gpu_pct", "ping_ms"],
      ...performanceHistory.map((sample) => [
        new Date(sample.at).toISOString(),
        sample.cpu.toFixed(1),
        sample.ram.toFixed(1),
        sample.gpu == null ? "" : sample.gpu.toFixed(1),
        sample.ping == null ? "" : sample.ping.toFixed(1),
      ]),
    ];
    const csv = `\uFEFF${rows.map((row) => row.join(";")).join("\r\n")}`;
    downloadTextFile(
      `systempulse-desempenho-${new Date().toISOString().slice(0, 10)}.csv`,
      csv,
      "text/csv;charset=utf-8",
    );
  };

  return (
    <div className="grid-2" role="tabpanel" aria-label="Histórico de Desempenho">
      <div className="card performance-history-card">
        <div className="performance-heading">
          <div>
            <div className="card-title">
              <Activity size={15} color="#71cdb0" /> Uso do sistema
            </div>
            <p className="card-sub">
              Amostras a cada 30 s · retenção local de até 24 h · sem envio pela rede
            </p>
          </div>
          <div className="performance-actions">
            <button
              type="button"
              className="btn"
              onClick={handleExportCsv}
              disabled={!performanceHistory.length}
            >
              Exportar CSV
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={onClearHistory}
              disabled={!performanceHistory.length}
            >
              Limpar
            </button>
          </div>
        </div>
        {performanceHistory.length < 2 ? (
          <div className="empty-state">
            <div className="empty-state-icon">
              <Activity size={21} />
            </div>
            <strong>Coletando histórico</strong>
            <span>
              Deixe esta tela aberta por pelo menos 30 segundos para começar a comparar as medições.
            </span>
          </div>
        ) : (
          <>
            <div className="performance-chart-legend">
              <span>
                <i className="legend-cpu" /> CPU
              </span>
              <span>
                <i className="legend-ram" /> RAM
              </span>
            </div>
            <div className="performance-chart-wrap">
              <div className="performance-y-labels">
                <span>100%</span>
                <span>50%</span>
                <span>0%</span>
              </div>
              <svg
                className="performance-chart"
                viewBox="0 0 760 150"
                preserveAspectRatio="none"
                role="img"
                aria-label="Histórico de uso de CPU e RAM"
              >
                <line x1="0" y1="0" x2="760" y2="0" />
                <line x1="0" y1="75" x2="760" y2="75" />
                <line x1="0" y1="150" x2="760" y2="150" />
                <polyline className="chart-cpu" points={cpuPoints} />
                <polyline className="chart-ram" points={ramPoints} />
              </svg>
            </div>
            <div className="performance-chart-labels">
              <span>
                {recentSamples[0] ? new Date(recentSamples[0].at).toLocaleTimeString() : ""}
              </span>
              <span>Agora</span>
            </div>
            <div className="performance-summary">
              <span>
                GPU atual{" "}
                <strong>
                  {snapshot.gpu.available
                    ? `${snapshot.gpu.utilization_pct.toFixed(0)}%`
                    : "Sem leitura"}
                </strong>
              </span>
              <span>
                Ping atual{" "}
                <strong>
                  {snapshot.network.current_ping_ms == null
                    ? "Sem leitura"
                    : `${snapshot.network.current_ping_ms.toFixed(1)} ms`}
                </strong>
              </span>
              <span>
                Amostras <strong>{performanceHistory.length}</strong>
              </span>
            </div>
          </>
        )}
      </div>
      <div className="card performance-process-card">
        <div className="card-title">
          <Cpu size={15} color="#78c3df" /> Maior consumo neste momento
        </div>
        <p className="card-sub">Valores instantâneos, ordenados pelo uso de CPU.</p>
        <div className="performance-process-list">
          {topProcesses.map((process) => (
            <div className="performance-process-row" key={process.pid}>
              <span className="performance-process-name" title={process.exe_name}>
                {process.exe_name}
                <small>PID {process.pid}</small>
              </span>
              <span>
                {process.cpu_pct.toFixed(1)}%<small>CPU</small>
              </span>
              <span>
                {process.memory_mb.toFixed(0)} MB<small>RAM</small>
              </span>
            </div>
          ))}
          {!snapshot.processes.length && (
            <div className="empty-state">
              <span>Nenhum processo disponível para exibir.</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
