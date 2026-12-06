import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { api } from "./lib/tauri";
import { CareDashboard } from "./pages/CareDashboard";
import { CleanerPage } from "./pages/CleanerPage";
import { DriversPage } from "./pages/DriversPage";
import { GamePulsePage } from "./pages/GamePulsePage";
import { RescueCenterPage } from "./pages/RescueCenterPage";
import { ToolboxPage } from "./pages/ToolboxPage";
import { TunerPage } from "./pages/TunerPage";
import type { DashboardSnapshot, NavPage, OneClickScanReport } from "./types";

export default function App() {
  const [page, setPage] = useState<NavPage>("care");
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  const [careReport, setCareReport] = useState<OneClickScanReport | null>(null);
  const [scanningCare, setScanningCare] = useState(false);
  const [careProgress, setCareProgress] = useState("");

  const refreshDaemon = useCallback(async () => {
    try {
      const snap = await api.getDashboardSnapshot();
      setSnapshot(snap);
    } catch {
      // ignore transient error
    }
  }, []);

  useEffect(() => {
    void refreshDaemon();
    const timer = setInterval(() => {
      void refreshDaemon();
    }, 3000);

    const unlisten = listen<{ step: string; pct: number }>("care://progress", (ev) => {
      setCareProgress(`${ev.payload.step} (${ev.payload.pct}%)`);
    });

    return () => {
      clearInterval(timer);
      void unlisten.then((u) => u());
    };
  }, [refreshDaemon]);

  const handleOneClickScan = async () => {
    setScanningCare(true);
    setCareProgress("Iniciando varredura...");
    try {
      const rep = await api.runOneClickScan();
      setCareReport(rep);
    } finally {
      setScanningCare(false);
    }
  };

  const handleApplyFix = async (
    cleanIds: string[],
    enableSafeTweaks: boolean,
    createRp: boolean
  ) => {
    const res = await api.applyOneClickCare(cleanIds, enableSafeTweaks, createRp);
    setCareReport(res.new_scan);
    return res;
  };

  const isElevated = snapshot?.is_elevated ?? false;

  return (
    <div className="suite-shell">
      <Sidebar
        activePage={page}
        onSelect={setPage}
        isElevated={isElevated}
        onElevate={() => void api.elevateToAdmin(page)}
        turboProfile={snapshot?.turbo_profile ?? "gaming"}
        gameActive={snapshot?.mode === "gaming"}
      />

      <div className="main-column">
        <header className="topbar">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span style={{ fontWeight: 700, fontSize: 14 }}>
              {page === "care" && "1-Click Care"}
              {page === "drivers" && "Atualizador de Drivers & Game Runtimes"}
              {page === "cleaner" && "Limpeza Profunda & Registro Seguro"}
              {page === "tuner" && "Acelerar Boot & Otimizações de Sistema"}
              {page === "gameboost" && "GamePulse Turbo"}
              {page === "toolbox" && "Caixa de Ferramentas"}
              {page === "rescue" && "Centro de Resgate & Rollback"}
            </span>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            {snapshot && (
              <>
                <span className="pill muted">
                  CPU {snapshot.cpu_total_pct.toFixed(0)}% • RAM {snapshot.ram_used_pct.toFixed(0)}%
                </span>
                <span
                  className={`pill ${
                    snapshot.mode === "gaming"
                      ? "green"
                      : snapshot.mode === "work_focus"
                        ? "sky"
                        : "muted"
                  }`}
                >
                  {snapshot.mode === "gaming"
                    ? `Game Boost: ${snapshot.active_game?.exe_name ?? "ON"}`
                    : snapshot.mode === "work_focus"
                      ? "Modo Trabalho"
                      : "Standby"}
                </span>
              </>
            )}
          </div>
        </header>

        <main className="content-scroll">
          {page === "care" && (
            <CareDashboard
              scanReport={careReport}
              scanning={scanningCare}
              progressText={careProgress}
              onScan={handleOneClickScan}
              onApplyFix={handleApplyFix}
              onNavigate={setPage}
              isElevated={isElevated}
            />
          )}
          {page === "drivers" && <DriversPage isElevated={isElevated} />}
          {page === "cleaner" && <CleanerPage isElevated={isElevated} />}
          {page === "tuner" && <TunerPage isElevated={isElevated} />}
          {page === "gameboost" && (
            <GamePulsePage snapshot={snapshot} onRefresh={refreshDaemon} />
          )}
          {page === "toolbox" && <ToolboxPage isElevated={isElevated} />}
          {page === "rescue" && (
            <RescueCenterPage isElevated={isElevated} onAfterRollback={refreshDaemon} />
          )}
        </main>
      </div>
    </div>
  );
}
