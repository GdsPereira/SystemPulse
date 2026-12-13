import type { DashboardSnapshot } from "../types";

export interface PerformanceSample {
  at: number;
  cpu: number;
  ram: number;
  gpu: number | null;
  ping: number | null;
}

export const PERFORMANCE_HISTORY_KEY = "systempulse.performance.history.v1";
export const PERFORMANCE_SAMPLE_INTERVAL_MS = 30_000;
const PERFORMANCE_RETENTION_MS = 24 * 60 * 60 * 1000;

function parseSample(raw: unknown, cutoff: number): PerformanceSample | null {
  if (!raw || typeof raw !== "object") return null;
  const entry = raw as Record<string, unknown>;
  if (
    typeof entry.at !== "number" ||
    !Number.isFinite(entry.at) ||
    entry.at < cutoff ||
    typeof entry.cpu !== "number" ||
    !Number.isFinite(entry.cpu) ||
    typeof entry.ram !== "number" ||
    !Number.isFinite(entry.ram)
  ) {
    return null;
  }

  const gpu = typeof entry.gpu === "number" && Number.isFinite(entry.gpu) ? entry.gpu : null;
  const ping = typeof entry.ping === "number" && Number.isFinite(entry.ping) ? entry.ping : null;

  return {
    at: entry.at,
    cpu: entry.cpu,
    ram: entry.ram,
    gpu,
    ping,
  };
}

export function loadPerformanceHistory(): PerformanceSample[] {
  try {
    const raw = localStorage.getItem(PERFORMANCE_HISTORY_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const cutoff = Date.now() - PERFORMANCE_RETENTION_MS;
    const valid: PerformanceSample[] = [];
    for (const item of parsed) {
      const sample = parseSample(item, cutoff);
      if (sample) valid.push(sample);
    }
    return valid;
  } catch {
    return [];
  }
}

export function clearPerformanceHistory(): void {
  try {
    localStorage.removeItem(PERFORMANCE_HISTORY_KEY);
  } catch {
    /* storage can be unavailable */
  }
}

export function recordPerformanceSample(
  snapshot: DashboardSnapshot,
  at = Date.now(),
): PerformanceSample[] {
  const sample: PerformanceSample = {
    at,
    cpu: snapshot.cpu_total_pct,
    ram: snapshot.ram_used_pct,
    gpu: snapshot.gpu.available ? snapshot.gpu.utilization_pct : null,
    ping: snapshot.network.current_ping_ms,
  };
  const cutoff = at - PERFORMANCE_RETENTION_MS;
  const next = [...loadPerformanceHistory().filter((item) => item.at >= cutoff), sample];
  try {
    localStorage.setItem(PERFORMANCE_HISTORY_KEY, JSON.stringify(next));
  } catch {
    /* storage can be unavailable */
  }
  return next;
}
