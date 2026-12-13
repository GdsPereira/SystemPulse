import { beforeEach, describe, expect, it } from "vitest";
import type { DashboardSnapshot } from "../types";
import {
  clearPerformanceHistory,
  loadPerformanceHistory,
  PERFORMANCE_HISTORY_KEY,
  recordPerformanceSample,
} from "./performanceHistory";

function makeSnapshot(cpu = 42, ram = 64): DashboardSnapshot {
  return {
    cpu_total_pct: cpu,
    ram_used_pct: ram,
    gpu: { available: true, utilization_pct: 55 },
    network: { current_ping_ms: 18 },
  } as unknown as DashboardSnapshot;
}

describe("performanceHistory", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("returns empty array when storage contains malformed JSON", () => {
    localStorage.setItem(PERFORMANCE_HISTORY_KEY, "{not valid json");
    expect(loadPerformanceHistory()).toEqual([]);
  });

  it("returns empty array when storage contains non-array JSON", () => {
    localStorage.setItem(PERFORMANCE_HISTORY_KEY, JSON.stringify({ at: 1 }));
    expect(loadPerformanceHistory()).toEqual([]);
  });

  it("filters out null, non-object, invalid, and expired entries without throwing", () => {
    const now = Date.now();
    const expired = now - 25 * 60 * 60 * 1000;
    localStorage.setItem(
      PERFORMANCE_HISTORY_KEY,
      JSON.stringify([
        null,
        undefined,
        "bad",
        123,
        { at: now, cpu: "NaN", ram: 50 },
        { at: expired, cpu: 10, ram: 20, gpu: null, ping: null },
        { at: now - 1000, cpu: 25, ram: 45, gpu: 30, ping: 12 },
        { at: now - 500, cpu: 30, ram: 50, gpu: "bad", ping: null },
      ]),
    );

    const loaded = loadPerformanceHistory();
    expect(loaded).toEqual([
      { at: now - 1000, cpu: 25, ram: 45, gpu: 30, ping: 12 },
      { at: now - 500, cpu: 30, ram: 50, gpu: null, ping: null },
    ]);
  });

  it("records and clears performance history using PERFORMANCE_HISTORY_KEY", () => {
    const now = Date.now();
    const saved = recordPerformanceSample(makeSnapshot(33, 71), now);
    expect(saved).toHaveLength(1);
    expect(saved[0]).toEqual({
      at: now,
      cpu: 33,
      ram: 71,
      gpu: 55,
      ping: 18,
    });
    expect(localStorage.getItem(PERFORMANCE_HISTORY_KEY)).not.toBeNull();

    clearPerformanceHistory();
    expect(localStorage.getItem(PERFORMANCE_HISTORY_KEY)).toBeNull();
    expect(loadPerformanceHistory()).toEqual([]);
  });
});
