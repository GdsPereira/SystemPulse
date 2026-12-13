import type { DashboardSnapshot } from "../types";

export interface PerformanceSample {
  at: number;
  cpu: number;
  ram: number;
  gpu: number | null;
  ping: number | null;
}

const PERFORMANCE_HISTORY_KEY = "systempulse.performance.history.v1";
export const PERFORMANCE_SAMPLE_INTERVAL_MS = 30_000;
const PERFORMANCE_RETENTION_MS = 24 * 60 * 60 * 1000;

export function loadPerformanceHistory(): PerformanceSample[] {
  try {
    const raw = localStorage.getItem(PERFORMANCE_HISTORY_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as PerformanceSample[];
    if (!Array.isArray(parsed)) return [];
    const cutoff = Date.now() - PERFORMANCE_RETENTION_MS;
    return parsed.filter((sample) =>
      Number.isFinite(sample.at) && sample.at >= cutoff &&
      Number.isFinite(sample.cpu) && Number.isFinite(sample.ram),
    );
  } catch {
    return [];
  }
}

export function recordPerformanceSample(snapshot: DashboardSnapshot, at = Date.now()): PerformanceSample[] {
  const sample: PerformanceSample = {
    at,
    cpu: snapshot.cpu_total_pct,
    ram: snapshot.ram_used_pct,
    gpu: snapshot.gpu.available ? snapshot.gpu.utilization_pct : null,
    ping: snapshot.network.current_ping_ms,
  };
  const cutoff = at - PERFORMANCE_RETENTION_MS;
  const next = [...loadPerformanceHistory().filter((item) => item.at >= cutoff), sample];
  try { localStorage.setItem(PERFORMANCE_HISTORY_KEY, JSON.stringify(next)); } catch { /* storage can be unavailable */ }
  return next;
}
