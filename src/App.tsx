import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Sidebar } from "./components/Sidebar";
import { useToast } from "./components/ToastProvider";
import { PERFORMANCE_SAMPLE_INTERVAL_MS, recordPerformanceSample } from "./lib/performanceHistory";
import { api } from "./lib/tauri";
import { CareDashboard } from "./pages/CareDashboard";
import { CleanerPage } from "./pages/CleanerPage";
import { DiagnosticsPage } from "./pages/DiagnosticsPage";
import { DriversPage } from "./pages/DriversPage";
import { GamePulsePage } from "./pages/GamePulsePage";
import { RescueCenterPage } from "./pages/RescueCenterPage";
import { SecurityPage } from "./pages/SecurityPage";
import { SoftwarePage } from "./pages/SoftwarePage";
import { ToolboxPage } from "./pages/ToolboxPage";
import { TunerPage } from "./pages/TunerPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import type { DashboardSnapshot, NavPage, OneClickScanReport } from "./types";

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

const PAGE_META: Record<NavPage, { title: string; description: string; section: string }> = {
  care: {
    title: "Visão geral",
    description: "Acompanhe a saúde do sistema e escolha o próximo cuidado.",
    section: "Início",
  },
  drivers: {
    title: "Drivers",
    description: "Confira dispositivos, ofertas do Windows Update e runtimes.",
    section: "Sistema",
  },
  cleaner: {
    title: "Limpeza",
    description: "Revise arquivos recuperáveis antes de remover qualquer item.",
    section: "Sistema",
  },
  tuner: {
    title: "Inicialização e desempenho",
    description: "Revise aplicativos de inicialização e ajustes reversíveis.",
    section: "Sistema",
  },
  gameboost: {
    title: "GamePulse Turbo",
    description: "Acompanhe o perfil ativo e os recursos de desempenho.",
    section: "GamePulse",
  },
  toolbox: {
    title: "Caixa de ferramentas",
    description: "Acesse diagnósticos e reparos do Windows.",
    section: "Ferramentas",
  },
  security: {
    title: "Segurança",
    description: "Consulte o estado informado pelo Defender e pelo Firewall.",
    section: "Sistema",
  },
  software: {
    title: "Aplicativos",
    description: "Consulte atualizações e programas gerenciados pelo winget.",
    section: "Ferramentas",
  },
  diagnostics: {
    title: "Diagnóstico",
    description: "Confira armazenamento, reinicialização pendente e eventos recentes.",
    section: "Sistema",
  },
  updates: {
    title: "Windows Update",
    description: "Revise atualizações disponíveis antes de instalá-las.",
    section: "Sistema",
  },
  rescue: {
    title: "Centro de Resgate",
    description: "Consulte backups, histórico local e opções de reversão.",
    section: "GamePulse",
  },
};

export default function App() {
  const toast = useToast();
  const [page, setPage] = useState<NavPage>("care");
  const [snapshot, setSnapshot] = useState<DashboardSnapshot | null>(null);
  const [careReport, setCareReport] = useState<OneClickScanReport | null>(null);
  const [scanningCare, setScanningCare] = useState(false);
  const [careProgress, setCareProgress] = useState("");
  const lastPerformanceSampleAt = useRef(0);
  const isFetchingRef = useRef(false);
  const daemonDisconnectedRef = useRef(false);

  const refreshDaemon = useCallback(async () => {
    if (isFetchingRef.current) return;
    isFetchingRef.current = true;
    try {
      const snap = await api.getDashboardSnapshot();
      setSnapshot(snap);
      if (daemonDisconnectedRef.current) {
        daemonDisconnectedRef.current = false;
      }
    } catch (err) {
      if (!daemonDisconnectedRef.current) {
        daemonDisconnectedRef.current = true;
        toast.error(`Falha ao atualizar telemetria do sistema: ${errorMessage(err)}`);
      }
    } finally {
      isFetchingRef.current = false;
    }
  }, [toast]);

  useEffect(() => {
    if (!document.hidden) {
      void refreshDaemon();
    }

    const timer = setInterval(() => {
      if (!document.hidden) {
        void refreshDaemon();
      }
    }, 3000);

    const handleVisibilityChange = () => {
      if (!document.hidden) {
        void refreshDaemon();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityChange);

    let cancelled = false;
    let unlistenFn: (() => void) | null = null;
    listen<{ step: string; pct: number }>("care://progress", (ev) => {
      if (!cancelled) {
        setCareProgress(`${ev.payload.step} (${ev.payload.pct}%)`);
      }
    })
      .then((u) => {
        if (cancelled) {
          u();
        } else {
          unlistenFn = u;
        }
      })
      .catch((err) => {
        console.error("[App] Failed to listen to care://progress", err);
      });

    return () => {
      cancelled = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      if (unlistenFn) {
        unlistenFn();
      }
    };
  }, [refreshDaemon]);

  useEffect(() => {
    if (!snapshot) return;
    const now = Date.now();
    if (now - lastPerformanceSampleAt.current < PERFORMANCE_SAMPLE_INTERVAL_MS) return;
    lastPerformanceSampleAt.current = now;
    recordPerformanceSample(snapshot, now);
  }, [snapshot]);

  const handleOneClickScan = async () => {
    setScanningCare(true);
    setCareProgress("Iniciando varredura...");
    try {
      const rep = await api.runOneClickScan();
      setCareReport(rep);
    } catch (err) {
      toast.error(`Falha na varredura do sistema: ${errorMessage(err)}`);
    } finally {
      setScanningCare(false);
    }
  };

  const handleApplyFix = async (
    cleanIds: string[],
    enableSafeTweaks: boolean,
    createRp: boolean,
  ) => {
    const res = await api.applyOneClickCare(cleanIds, enableSafeTweaks, createRp);
    setCareReport(res.new_scan);
    return res;
  };

  const handleElevate = async () => {
    try {
      await api.elevateToAdmin(page);
    } catch (err) {
      toast.error(`Não foi possível elevar para Administrador: ${errorMessage(err)}`);
    }
  };

  const isElevated = snapshot?.is_elevated ?? false;
  const pageMeta = PAGE_META[page];

  return (
    <div className="suite-shell">
      <Sidebar
        activePage={page}
        onSelect={setPage}
        isElevated={isElevated}
        onElevate={() => void handleElevate()}
        turboProfile={snapshot?.turbo_profile ?? "gaming"}
        gameActive={snapshot?.mode === "gaming"}
      />

      <div className="main-column">
        <header className="topbar">
          <div className="page-heading">
            <div className="eyebrow">
              {pageMeta.section} <span>/</span> SystemPulse
            </div>
            <h1>{pageMeta.title}</h1>
            <p>{pageMeta.description}</p>
          </div>

          <div className="topbar-status">
            {snapshot && (
              <>
                <div className="live-metric">
                  <span>CPU</span>
                  <strong>{snapshot.cpu_total_pct.toFixed(0)}%</strong>
                </div>
                <div className="live-metric">
                  <span>RAM</span>
                  <strong>{snapshot.ram_used_pct.toFixed(0)}%</strong>
                </div>
                <span
                  className={`mode-status ${
                    snapshot.mode === "gaming"
                      ? "mode-status-game"
                      : snapshot.mode === "work_focus"
                        ? "mode-status-focus"
                        : "mode-status-idle"
                  }`}
                >
                  <span className="mode-dot" />
                  {snapshot.mode === "gaming"
                    ? (snapshot.active_game?.exe_name ?? "GamePulse ativo")
                    : snapshot.mode === "work_focus"
                      ? "Projeto / Trabalho"
                      : "GamePulse pronto"}
                </span>
              </>
            )}
          </div>
        </header>

        <main className="content-scroll">
          <ErrorBoundary sectionName={pageMeta.title} key={page}>
            {page === "care" && (
              <CareDashboard
                scanReport={careReport}
                scanning={scanningCare}
                progressText={careProgress}
                onScan={() => void handleOneClickScan()}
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
            {page === "security" && <SecurityPage />}
            {page === "software" && <SoftwarePage />}
            {page === "diagnostics" && <DiagnosticsPage />}
            {page === "updates" && <UpdatesPage isElevated={isElevated} />}
            {page === "rescue" && (
              <RescueCenterPage isElevated={isElevated} onAfterRollback={refreshDaemon} />
            )}
          </ErrorBoundary>
        </main>
      </div>
    </div>
  );
}
