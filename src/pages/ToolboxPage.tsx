import { listen } from "@tauri-apps/api/event";
import { FolderOpen, HardDrive, Search, Terminal, Trash2, Wrench, XCircle } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api, formatBytes } from "../lib/tauri";
import type { DiskAnalysisReport, RepairToolId } from "../types";

interface ToolboxPageProps {
  isElevated: boolean;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

const REPAIR_TOOLS: {
  id: RepairToolId;
  title: string;
  desc: string;
  admin: boolean;
}[] = [
  {
    id: "sfc_scan",
    title: "SFC /scannow",
    desc: "Verifica e repara arquivos protegidos do sistema Windows corrompidos.",
    admin: true,
  },
  {
    id: "dism_check_health",
    title: "DISM CheckHealth",
    desc: "Checagem rápida se há corrupção registrada na imagem do Windows.",
    admin: true,
  },
  {
    id: "dism_restore_health",
    title: "DISM RestoreHealth",
    desc: "Repara a imagem Component Store (WinSxS) via Windows Update.",
    admin: true,
  },
  {
    id: "network_reset",
    title: "Reset Completo de Rede",
    desc: "Executa ipconfig /flushdns, netsh winsock reset e netsh int ip reset.",
    admin: true,
  },
  {
    id: "rebuild_icon_cache",
    title: "Reconstruir Cache de Ícones",
    desc: "Corrige ícones em branco ou corrompidos na Área de Trabalho e Explorer.",
    admin: false,
  },
  {
    id: "chkdsk_scan",
    title: "Verificar disco (CHKDSK)",
    desc: "Verifica o volume C: sem agendar correções nem reiniciar o computador.",
    admin: true,
  },
  {
    id: "memory_diagnostic",
    title: "Diagnóstico de Memória",
    desc: "Abre a ferramenta do Windows para agendar teste de memória após reinicialização.",
    admin: false,
  },
];

export function ToolboxPage({ isElevated }: ToolboxPageProps) {
  const confirm = useConfirm();
  const toast = useToast();
  const [logs, setLogs] = useState<string[]>([]);
  const [runningRepair, setRunningRepair] = useState(false);
  const [repairSummary, setRepairSummary] = useState<string | null>(null);
  const consoleRef = useRef<HTMLDivElement | null>(null);

  const [rootPath, setRootPath] = useState("");
  const [minMb, setMinMb] = useState(100);
  const [scanningDisk, setScanningDisk] = useState(false);
  const [diskReport, setDiskReport] = useState<DiskAnalysisReport | null>(null);
  const [diskMsg, setDiskMsg] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    let unlistenFn: (() => void) | null = null;
    listen<string>("toolbox://log", (ev) => {
      if (!cancelled) {
        setLogs((prev) => [...prev.slice(-300), ev.payload]);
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
        console.error("[ToolboxPage] Failed to listen to toolbox://log", err);
      });

    return () => {
      cancelled = true;
      if (unlistenFn) {
        unlistenFn();
      }
    };
  }, []);

  useEffect(() => {
    if (logs.length > 0 && consoleRef.current) {
      consoleRef.current.scrollTop = consoleRef.current.scrollHeight;
    }
  }, [logs.length]);

  const handleRepair = async (tool: RepairToolId) => {
    if (runningRepair || busyKey !== null) return;
    const selectedTool = REPAIR_TOOLS.find((item) => item.id === tool);
    const accepted = await confirm({
      title: `Executar ${selectedTool?.title ?? tool}`,
      description: `${selectedTool?.desc ?? ""} Esta ferramenta pode alterar o Windows ou exigir reinicialização.`,
      confirmLabel: "Executar",
      cancelLabel: "Cancelar",
    });
    if (!accepted) return;

    setRunningRepair(true);
    setBusyKey(`repair:${tool}`);
    setRepairSummary(null);
    setLogs([]);
    try {
      const res = await api.runRepairTool(tool);
      setRepairSummary(res.summary);
      toast.success(res.summary);
    } catch (e) {
      const msg = errorMessage(e);
      setLogs((prev) => [...prev, `ERRO: ${msg}`]);
      toast.error(`Falha ao executar ${selectedTool?.title ?? tool}: ${msg}`);
    } finally {
      setRunningRepair(false);
      setBusyKey(null);
    }
  };

  const handleScanDisk = async () => {
    if (scanningDisk) return;
    setScanningDisk(true);
    setDiskMsg(null);
    try {
      const res = await api.scanLargeFiles(rootPath.trim() || null, minMb);
      setDiskReport(res);
    } catch (e) {
      const msg = errorMessage(e);
      setDiskMsg(msg);
      toast.error(`Falha ao analisar disco: ${msg}`);
    } finally {
      setScanningDisk(false);
    }
  };

  const handleCancelScan = async () => {
    try {
      await api.cancelLargeFileScan();
    } catch (e) {
      const msg = errorMessage(e);
      setDiskMsg(msg);
      toast.error(`Falha ao cancelar análise: ${msg}`);
    }
  };

  const handleReveal = async (path: string) => {
    const key = `reveal:${path}`;
    if (busyKey !== null) return;
    setBusyKey(key);
    try {
      await api.revealInExplorer(path);
    } catch (e) {
      const msg = errorMessage(e);
      setDiskMsg(msg);
      toast.error(`Falha ao abrir no Explorer: ${msg}`);
    } finally {
      setBusyKey(null);
    }
  };

  const handleTrash = async (path: string) => {
    const key = `trash:${path}`;
    if (busyKey !== null) return;
    const accepted = await confirm({
      title: "Mover arquivo para a Lixeira",
      description: `Mover "${path}" para a Lixeira do Windows?`,
      confirmLabel: "Mover para Lixeira",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusyKey(key);
    try {
      await api.trashFile(path);
      const text = `Arquivo movido com segurança para a Lixeira: ${path}`;
      setDiskMsg(text);
      toast.success(text);
      setDiskReport((prev) =>
        prev
          ? {
              ...prev,
              top_files: prev.top_files.filter((f) => f.path !== path),
            }
          : null,
      );
    } catch (e) {
      const msg = errorMessage(e);
      setDiskMsg(msg);
      toast.error(`Falha ao mover arquivo para a Lixeira: ${msg}`);
    } finally {
      setBusyKey(null);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card">
        <h2 className="card-title" style={{ fontSize: 17 }}>
          <Wrench size={18} color="#38bdf8" /> Caixa de Ferramentas — Reparo & Analisador de Disco
        </h2>
        <p className="card-sub">
          Utilitários nativos de bancada com streaming em tempo real e exclusão segura via Lixeira
          (nunca permanente).
        </p>
      </div>

      {/* Ferramentas de Reparo */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div className="card-title">
          <Terminal size={16} color="#10b981" /> Reparador do Windows & Rede
        </div>
        <div className="grid-3">
          {REPAIR_TOOLS.map((t) => {
            const locked = t.admin && !isElevated;
            const isThisRunning = busyKey === `repair:${t.id}`;
            return (
              <div
                key={t.id}
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 10,
                  padding: 12,
                  background: "var(--bg-subtle)",
                  display: "flex",
                  flexDirection: "column",
                  justifyContent: "space-between",
                  gap: 10,
                }}
              >
                <div>
                  <div style={{ fontWeight: 700 }}>{t.title}</div>
                  <div className="card-sub" style={{ marginTop: 4 }}>
                    {t.desc}
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-cyan"
                  disabled={runningRepair || locked || busyKey !== null}
                  onClick={() => void handleRepair(t.id)}
                >
                  {locked
                    ? "Requer Admin"
                    : isThisRunning
                      ? "Executando..."
                      : runningRepair
                        ? "Aguarde..."
                        : "Executar"}
                </button>
              </div>
            );
          })}
        </div>

        {repairSummary && <div className="toast-banner">{repairSummary}</div>}

        {logs.length > 0 && (
          <div className="console-box" ref={consoleRef}>
            {logs.join("\n")}
          </div>
        )}
      </div>

      {/* Analisador de Arquivos Grandes */}
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 10,
          }}
        >
          <div className="card-title">
            <HardDrive size={16} color="#f59e0b" /> Analisador de Arquivos Pesados
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <input
              className="input"
              aria-label="Pasta raiz para análise de arquivos grandes"
              style={{ width: 250 }}
              placeholder="Pasta raiz (vazio = Perfil do Usuário)"
              value={rootPath}
              onChange={(e) => setRootPath(e.target.value)}
            />
            <input
              className="input"
              aria-label="Tamanho mínimo em megabytes"
              type="number"
              style={{ width: 90 }}
              value={minMb}
              min={10}
              onChange={(e) => setMinMb(Number(e.target.value) || 50)}
              title="Tamanho mínimo em MB"
            />
            <span className="card-sub">MB+</span>
            {scanningDisk ? (
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => void handleCancelScan()}
              >
                <XCircle size={14} /> Cancelar
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleScanDisk()}
              >
                <Search size={14} /> Analisar Espaço
              </button>
            )}
          </div>
        </div>

        {diskMsg && <div className="toast-banner">{diskMsg}</div>}

        {diskReport && (
          <>
            <div className="card-sub">
              Raiz: <b>{diskReport.root_path}</b> • {diskReport.files_scanned.toLocaleString()}{" "}
              arquivos inspecionados • Top {diskReport.top_files.length} arquivos somam{" "}
              <b>{formatBytes(diskReport.total_large_bytes)}</b>
            </div>
            <div style={{ maxHeight: 320, overflowY: "auto" }}>
              <table className="data-table">
                <thead>
                  <tr>
                    <th>Arquivo</th>
                    <th>Pasta</th>
                    <th>Tamanho</th>
                    <th>Ações</th>
                  </tr>
                </thead>
                <tbody>
                  {diskReport.top_files.map((f) => (
                    <tr key={f.path}>
                      <td style={{ fontWeight: 600 }}>{f.name}</td>
                      <td className="card-sub">{f.parent_dir}</td>
                      <td style={{ fontWeight: 700 }}>{formatBytes(f.size_bytes)}</td>
                      <td>
                        <div style={{ display: "flex", gap: 6 }}>
                          <button
                            type="button"
                            className="btn"
                            style={{ padding: "4px 8px" }}
                            disabled={busyKey !== null}
                            onClick={() => void handleReveal(f.path)}
                            title="Abrir no Explorer"
                            aria-label={`Abrir ${f.name} no Explorer`}
                          >
                            <FolderOpen size={13} />
                          </button>
                          <button
                            type="button"
                            className="btn btn-danger"
                            style={{ padding: "4px 8px" }}
                            disabled={busyKey !== null}
                            onClick={() => void handleTrash(f.path)}
                            title="Enviar para a Lixeira"
                          >
                            <Trash2 size={13} />{" "}
                            {busyKey === `trash:${f.path}` ? "Movendo..." : "Lixeira"}
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
