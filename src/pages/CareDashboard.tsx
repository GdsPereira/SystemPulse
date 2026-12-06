import {
  Activity,
  CheckCircle2,
  Cpu,
  ShieldCheck,
  Sparkles,
  Trash2,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { formatBytes } from "../lib/tauri";
import type { NavPage, OneClickFixReport, OneClickScanReport } from "../types";
import { HealthGauge } from "../components/HealthGauge";

interface CareDashboardProps {
  scanReport: OneClickScanReport | null;
  scanning: boolean;
  progressText: string;
  onScan: () => void;
  onApplyFix: (cleanIds: string[], enableSafeTweaks: boolean, createRp: boolean) => Promise<OneClickFixReport | null>;
  onNavigate: (page: NavPage) => void;
  isElevated: boolean;
}

export function CareDashboard({
  scanReport,
  scanning,
  progressText,
  onScan,
  onApplyFix,
  onNavigate,
  isElevated,
}: CareDashboardProps) {
  const [fixing, setFixing] = useState(false);
  const [enableSafeTweaks, setEnableSafeTweaks] = useState(true);
  const [createRp, setCreateRp] = useState(true);
  const [lastFixMsg, setLastFixMsg] = useState<string | null>(null);

  const handleFixNow = async () => {
    if (!scanReport) return;
    setFixing(true);
    setLastFixMsg(null);
    const defaultCleanIds = scanReport.cleaner_preview.categories
      .filter((c) => c.selected_by_default && (!c.requires_admin || isElevated))
      .map((c) => c.id);
    const res = await onApplyFix(defaultCleanIds, enableSafeTweaks, createRp);
    if (res) {
      const freed = res.cleaner_report ? formatBytes(res.cleaner_report.bytes_freed) : "0 B";
      const regCount = res.cleaner_report?.registry_removed ?? 0;
      setLastFixMsg(
        `Otimização concluída: ${freed} liberados, ${regCount} entradas órfãs removidas, ${res.tweaks_applied.length} ajustes aplicados.`
      );
    }
    setFixing(false);
  };

  const score = scanReport?.score ?? null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="hero-care">
        <HealthGauge
          score={score?.total_score ?? null}
          gradeLabel={score?.grade_label ?? "Pronto"}
          scanning={scanning}
          onScan={onScan}
        />

        <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
            <div>
              <h2 style={{ margin: 0, fontSize: 20, fontWeight: 750 }}>
                1-Click Care — Saúde Geral do Sistema
              </h2>
              <p style={{ margin: "4px 0 0 0", color: "var(--text-muted)" }}>
                {scanning
                  ? progressText || "Verificando drivers, lixo seguro, inicialização e rede..."
                  : scanReport
                    ? `${scanReport.recommended_actions.length} ponto(s) de melhoria encontrados. Espaço livre em C:\\: ${scanReport.free_c_pct.toFixed(1)}%.`
                    : "Clique em SCAN para diagnosticar drivers, caches, registro seguro, boot e GamePulse."}
              </p>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button className="btn" onClick={onScan} disabled={scanning || fixing}>
                {scanning ? "Analisando..." : "Re-escanear"}
              </button>
              {scanReport && (
                <button
                  className="btn btn-primary"
                  onClick={handleFixNow}
                  disabled={fixing || scanning}
                >
                  <Sparkles size={15} />
                  {fixing ? "Otimizando..." : "Otimizar Agora"}
                </button>
              )}
            </div>
          </div>

          {scanReport && (
            <div style={{ display: "flex", gap: 16, flexWrap: "wrap", fontSize: 12, color: "var(--text-muted)" }}>
              <label style={{ display: "inline-flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={enableSafeTweaks}
                  onChange={(e) => setEnableSafeTweaks(e.target.checked)}
                />
                Aplicar Modo de Jogo + Privacidade Segura
              </label>
              <label style={{ display: "inline-flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={createRp}
                  onChange={(e) => setCreateRp(e.target.checked)}
                  disabled={!isElevated}
                />
                Criar Ponto de Restauração antes (Admin)
              </label>
            </div>
          )}

          {lastFixMsg && (
            <div className="toast-banner">
              <span>{lastFixMsg}</span>
              <CheckCircle2 size={16} />
            </div>
          )}
        </div>
      </div>

      {/* 4 Pilares */}
      <div className="grid-4">
        <div className="card" style={{ cursor: "pointer" }} onClick={() => onNavigate("drivers")}>
          <div className="card-title">
            <Cpu size={15} color="#38bdf8" /> Drivers & Runtimes
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, margin: "6px 0" }}>
            {score ? `${score.drivers_score}/30` : "--/30"}
          </div>
          <p className="card-sub">
            {scanReport
              ? `${scanReport.driver_snapshot.total_devices} dispositivos • ${scanReport.driver_snapshot.problem_devices_count} erro(s) • ${scanReport.driver_snapshot.missing_runtimes_count} runtime(s) faltando`
              : "SetupAPI + WHQL + VC++/DirectX"}
          </p>
        </div>

        <div className="card" style={{ cursor: "pointer" }} onClick={() => onNavigate("cleaner")}>
          <div className="card-title">
            <Trash2 size={15} color="#10b981" /> Limpeza & Registro
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, margin: "6px 0" }}>
            {score ? `${score.cleaner_score}/20` : "--/20"}
          </div>
          <p className="card-sub">
            {scanReport
              ? `${formatBytes(scanReport.cleaner_preview.total_reclaimable_bytes)} recuperáveis • ${scanReport.cleaner_preview.total_registry_issues} entradas órfãs`
              : "Temps, Browsers seguros e .reg backup"}
          </p>
        </div>

        <div className="card" style={{ cursor: "pointer" }} onClick={() => onNavigate("tuner")}>
          <div className="card-title">
            <Zap size={15} color="#f59e0b" /> Boot & Performance
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, margin: "6px 0" }}>
            {score ? `${score.boot_perf_score}/25` : "--/25"}
          </div>
          <p className="card-sub">
            {scanReport
              ? `${scanReport.tuner_overview.startup_items.filter((i) => i.enabled).length} itens ativos no boot`
              : "StartupApproved + Energia + HAGS"}
          </p>
        </div>

        <div className="card" style={{ cursor: "pointer" }} onClick={() => onNavigate("gameboost")}>
          <div className="card-title">
            <Activity size={15} color="#a78bfa" /> Rede & GamePulse
          </div>
          <div style={{ fontSize: 22, fontWeight: 700, margin: "6px 0" }}>
            {score ? `${score.network_safety_score}/25` : "--/25"}
          </div>
          <p className="card-sub">
            {scanReport?.ping_ms != null
              ? `Ping 1.1.1.1: ${scanReport.ping_ms.toFixed(1)} ms`
              : "Latência, DNS e Contenção Passiva"}
          </p>
        </div>
      </div>

      {/* Recomendações */}
      <div className="card">
        <div className="card-title" style={{ marginBottom: 10 }}>
          <ShieldCheck size={16} color="#10b981" /> Diagnóstico e Ações Recomendadas
        </div>
        {!scanReport ? (
          <p className="card-sub">
            Execute a varredura acima para inspecionar sua máquina em segundos sem modificar nada.
          </p>
        ) : scanReport.recommended_actions.length === 0 ? (
          <div className="pill green">Sistema em excelente estado! Nenhuma ação pendente.</div>
        ) : (
          <table className="data-table">
            <thead>
              <tr>
                <th>Categoria</th>
                <th>Achado</th>
                <th>Detalhes</th>
                <th>Modo</th>
              </tr>
            </thead>
            <tbody>
              {scanReport.recommended_actions.map((act) => (
                <tr key={act.id}>
                  <td>
                    <span className="pill sky">{act.category}</span>
                  </td>
                  <td style={{ fontWeight: 600 }}>{act.title}</td>
                  <td style={{ color: "var(--text-muted)" }}>{act.detail}</td>
                  <td>
                    {act.auto_fixable ? (
                      <span className="pill green">1-Click Fix</span>
                    ) : (
                      <span className="pill amber">Manual / Aba</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}
