import { listen } from "@tauri-apps/api/event";
import { FolderOpen, HardDrive, Search, Terminal, Trash2, Wrench, XCircle } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, formatBytes } from "../lib/tauri";
import type { DiskAnalysisReport, RepairToolId } from "../types";

interface ToolboxPageProps {
  isElevated: boolean;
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
  const [logs, setLogs] = useState<string[]>([]);
  const [runningRepair, setRunningRepair] = useState(false);
  const [repairSummary, setRepairSummary] = useState<string | null>(null);
  const consoleRef = useRef<HTMLDivElement | null>(null);

  const [rootPath, setRootPath] = useState("");
  const [minMb, setMinMb] = useState(100);
  const [scanningDisk, setScanningDisk] = useState(false);
  const [diskReport, setDiskReport] = useState<DiskAnalysisReport | null>(null);
  const [diskMsg, setDiskMsg] = useState<string | null>(null);

  useEffect(() => {
    const unlistenPromise = listen<string>("toolbox://log", (ev) => {
      setLogs((prev) => [...prev.slice(-300), ev.payload]);
    });
    return () => {
      void unlistenPromise.then((u) => u());
    };
  }, []);

  useEffect(() => {
    if (consoleRef.current) {
      consoleRef.current.scrollTop = consoleRef.current.scrollHeight;
    }
  }, [logs]);

  const handleRepair = async (tool: RepairToolId) => {
    const selectedTool = REPAIR_TOOLS.find((item) => item.id === tool);
    if (!window.confirm(`Executar ${selectedTool?.title ?? tool}?\n\n${selectedTool?.desc ?? ""}\n\nEsta ferramenta pode alterar o Windows ou exigir reinicialização.`)) return;
    setRunningRepair(true);
    setRepairSummary(null);
    setLogs([]);
    try {
      const res = await api.runRepairTool(tool);
      setRepairSummary(res.summary);
    } catch (e) {
      setLogs((prev) => [...prev, `ERRO: ${String(e)}`]);
    } finally {
      setRunningRepair(false);
    }
  };

  const handleScanDisk = async () => {
    setScanningDisk(true);
    setDiskMsg(null);
    try {
      const res = await api.scanLargeFiles(rootPath.trim() || null, minMb);
      setDiskReport(res);
    } catch (e) {
      setDiskMsg(String(e));
    } finally {
      setScanningDisk(false);
    }
  };

  const handleTrash = async (path: string) => {
    try {
      await api.trashFile(path);
      setDiskMsg(`Arquivo movido com segurança para a Lixeira: ${path}`);
      setDiskReport((prev) =>
        prev
          ? {
              ...prev,
              top_files: prev.top_files.filter((f) => f.path !== path),
            }
          : null
      );
    } catch (e) {
      setDiskMsg(String(e));
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card">
        <h2 className="card-title" style={{ fontSize: 17 }}>
          <Wrench size={18} color="#38bdf8" /> Caixa de Ferramentas — Reparo & Analisador de Disco
        </h2>
        <p className="card-sub">
          Utilitários nativos de bancada com streaming em tempo real e exclusão segura via Lixeira (nunca permanente).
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
                  className="btn btn-cyan"
                  disabled={runningRepair || locked}
                  onClick={() => handleRepair(t.id)}
                >
                  {locked ? "Requer Admin" : runningRepair ? "Aguarde..." : "Executar"}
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
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 10 }}>
          <div className="card-title">
            <HardDrive size={16} color="#f59e0b" /> Analisador de Arquivos Pesados
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <input
              className="input"
              style={{ width: 250 }}
              placeholder="Pasta raiz (vazio = Perfil do Usuário)"
              value={rootPath}
              onChange={(e) => setRootPath(e.target.value)}
            />
            <input
              className="input"
              type="number"
              style={{ width: 90 }}
              value={minMb}
              min={10}
              onChange={(e) => setMinMb(Number(e.target.value) || 50)}
              title="Tamanho mínimo em MB"
            />
            <span className="card-sub">MB+</span>
            {scanningDisk ? (
              <button className="btn btn-danger" onClick={() => void api.cancelLargeFileScan()}>
                <XCircle size={14} /> Cancelar
              </button>
            ) : (
              <button className="btn btn-primary" onClick={handleScanDisk}>
                <Search size={14} /> Analisar Espaço
              </button>
            )}
          </div>
        </div>

        {diskMsg && <div className="toast-banner">{diskMsg}</div>}

        {diskReport && (
          <>
            <div className="card-sub">
              Raiz: <b>{diskReport.root_path}</b> • {diskReport.files_scanned.toLocaleString()} arquivos inspecionados • Top{" "}
              {diskReport.top_files.length} arquivos somam <b>{formatBytes(diskReport.total_large_bytes)}</b>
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
                            className="btn"
                            style={{ padding: "4px 8px" }}
                            onClick={() => void api.revealInExplorer(f.path)}
                            title="Abrir no Explorer"
                          >
                            <FolderOpen size={13} />
                          </button>
                          <button
                            className="btn btn-danger"
                            style={{ padding: "4px 8px" }}
                            onClick={() => handleTrash(f.path)}
                            title="Enviar para a Lixeira"
                          >
                            <Trash2 size={13} /> Lixeira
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
