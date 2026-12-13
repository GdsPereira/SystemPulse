import {
  Activity,
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Cpu,
  HardDrive,
  ShieldCheck,
  Sparkles,
  Trash2,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { HealthGauge } from "../components/HealthGauge";
import { formatBytes } from "../lib/tauri";
import type { NavPage, OneClickFixReport, OneClickScanReport } from "../types";

interface CareDashboardProps {
  scanReport: OneClickScanReport | null;
  scanning: boolean;
  progressText: string;
  onScan: () => void;
  onApplyFix: (
    cleanIds: string[],
    enableSafeTweaks: boolean,
    createRp: boolean,
  ) => Promise<OneClickFixReport | null>;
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
  const confirm = useConfirm();
  const [fixing, setFixing] = useState(false);
  const [enableSafeTweaks, setEnableSafeTweaks] = useState(false);
  const [createRp, setCreateRp] = useState(true);
  const [lastFixMsg, setLastFixMsg] = useState<string | null>(null);

  const score = scanReport?.score ?? null;
  const actions = scanReport?.recommended_actions ?? [];
  const canFix = Boolean(
    scanReport &&
      (scanReport.cleaner_preview.categories.some(
        (category) => category.selected_by_default && (!category.requires_admin || isElevated),
      ) ||
        enableSafeTweaks),
  );

  const handleFixNow = async () => {
    if (!scanReport) return;
    const selectedCategories = scanReport.cleaner_preview.categories.filter(
      (category) => category.selected_by_default && (!category.requires_admin || isElevated),
    );
    const cleanIds = selectedCategories.map((category) => category.id);
    const actionsToApply: string[] = [];
    if (cleanIds.length)
      actionsToApply.push(
        `limpar ${selectedCategories.map((category) => category.name).join(", ")}`,
      );
    if (enableSafeTweaks) actionsToApply.push("aplicar os ajustes seguros marcados");
    if (!actionsToApply.length) {
      setLastFixMsg("Nenhuma ação foi selecionada. A análise não alterou o sistema.");
      return;
    }
    const accepted = await confirm({
      title: "Aplicar ações selecionadas",
      description: `Confirma ${actionsToApply.join(" e ")}? A operação será registrada no histórico.`,
      confirmLabel: "Aplicar ações",
    });
    if (!accepted) return;

    setFixing(true);
    setLastFixMsg(null);
    try {
      const result = await onApplyFix(cleanIds, enableSafeTweaks, createRp);
      if (result) {
        const freed = result.cleaner_report
          ? formatBytes(result.cleaner_report.bytes_freed)
          : "0 B";
        setLastFixMsg(
          `Operação concluída: ${freed} liberados e ${result.tweaks_applied.length} ajuste(s) aplicado(s). Consulte o Centro de Resgate para ver o registro.`,
        );
      }
    } catch (error) {
      setLastFixMsg(`A operação falhou: ${String(error)}`);
    } finally {
      setFixing(false);
    }
  };

  const driversDetail = scanReport
    ? `${scanReport.driver_snapshot.total_devices} dispositivos · ${scanReport.driver_snapshot.problem_devices_count} com erro`
    : "Aguardando análise";
  const cleanupDetail = scanReport
    ? `${formatBytes(scanReport.cleaner_preview.total_reclaimable_bytes)} recuperáveis`
    : "Aguardando análise";
  const startupDetail = scanReport
    ? `${scanReport.tuner_overview.startup_items.filter((item) => item.enabled).length} itens habilitados`
    : "Aguardando análise";

  return (
    <div className="dashboard-page">
      <section className="dashboard-hero">
        <div className="dashboard-hero-gauge">
          <HealthGauge
            score={score?.total_score ?? null}
            gradeLabel={score?.grade_label ?? ""}
            scanning={scanning}
          />
        </div>
        <div className="dashboard-hero-content">
          <div className="dashboard-hero-kicker">
            <span
              className={`status-dot ${scanning ? "status-dot-pulse" : scanReport?.scan_complete ? "status-dot-good" : "status-dot-muted"}`}
            />
            {scanning
              ? "Verificação em andamento"
              : scanReport?.scan_complete
                ? "Última verificação completa"
                : scanReport
                  ? "Verificação parcial"
                  : "Pronto para analisar"}
          </div>
          <h2>Saúde do sistema</h2>
          <p>
            {scanning
              ? progressText || "Analisando dispositivos, armazenamento e configurações…"
              : scanReport
                ? scanReport.scan_complete
                  ? `${actions.length ? `${actions.length} ponto(s) para revisar.` : "Nenhuma ação pendente confirmada."} Espaço livre em C: ${scanReport.free_c_pct == null ? "não avaliado" : `${scanReport.free_c_pct.toFixed(1)}%`}.`
                  : `A análise ficou incompleta. ${scanReport.scan_issues.length} área(s) não puderam ser consultadas.`
                : "Execute uma análise para ver dados reais de manutenção e recomendações para este computador."}
          </p>
          <div className="dashboard-hero-actions">
            <button
              type="button"
              className="btn btn-primary btn-large"
              onClick={onScan}
              disabled={scanning || fixing}
            >
              <Activity size={16} />
              {scanning
                ? "Analisando sistema…"
                : scanReport
                  ? "Analisar novamente"
                  : "Analisar sistema"}
            </button>
            {scanReport && (
              <button
                type="button"
                className="btn btn-secondary btn-large"
                onClick={handleFixNow}
                disabled={fixing || scanning || !canFix}
              >
                <Sparkles size={16} /> {fixing ? "Aplicando…" : "Aplicar ações selecionadas"}
              </button>
            )}
          </div>
          {scanReport && (
            <div className="dashboard-options">
              <label className="check-option">
                <input
                  type="checkbox"
                  checked={enableSafeTweaks}
                  onChange={(event) => setEnableSafeTweaks(event.target.checked)}
                />
                Aplicar ajustes seguros
              </label>
              <label className="check-option">
                <input
                  type="checkbox"
                  checked={createRp}
                  onChange={(event) => setCreateRp(event.target.checked)}
                  disabled={!isElevated}
                />
                Criar ponto de restauração {isElevated ? "antes da operação" : "(requer Admin)"}
              </label>
            </div>
          )}
        </div>
      </section>

      {scanReport && !scanReport.scan_complete && (
        <div className="notice notice-warning" role="status">
          <AlertTriangle size={17} />
          <div>
            <strong>Análise parcial</strong>
            <span>
              {scanReport.scan_issues.join(" · ") || "Algumas áreas não retornaram dados."}
            </span>
          </div>
        </div>
      )}
      {lastFixMsg && (
        <div className="notice notice-info" role="status">
          {lastFixMsg.startsWith("Operação concluída") ? (
            <CheckCircle2 size={17} />
          ) : (
            <AlertTriangle size={17} />
          )}
          <span>{lastFixMsg}</span>
          <button
            type="button"
            className="notice-dismiss"
            onClick={() => setLastFixMsg(null)}
            aria-label="Fechar mensagem"
          >
            ×
          </button>
        </div>
      )}

      <section className="dashboard-stats" aria-label="Resumo do sistema">
        <button type="button" className="stat-card" onClick={() => onNavigate("drivers")}>
          <span className="stat-icon stat-icon-blue">
            <Cpu size={17} />
          </span>
          <span className="stat-copy">
            <span className="stat-label">Drivers e dispositivos</span>
            <strong>{score ? `${score.drivers_score}/30` : "—"}</strong>
            <small>{driversDetail}</small>
          </span>
          <ArrowRight className="stat-arrow" size={15} />
        </button>
        <button type="button" className="stat-card" onClick={() => onNavigate("cleaner")}>
          <span className="stat-icon stat-icon-green">
            <Trash2 size={17} />
          </span>
          <span className="stat-copy">
            <span className="stat-label">Limpeza segura</span>
            <strong>{score ? `${score.cleaner_score}/20` : "—"}</strong>
            <small>{cleanupDetail}</small>
          </span>
          <ArrowRight className="stat-arrow" size={15} />
        </button>
        <button type="button" className="stat-card" onClick={() => onNavigate("tuner")}>
          <span className="stat-icon stat-icon-amber">
            <Zap size={17} />
          </span>
          <span className="stat-copy">
            <span className="stat-label">Inicialização</span>
            <strong>{score ? `${score.boot_perf_score}/25` : "—"}</strong>
            <small>{startupDetail}</small>
          </span>
          <ArrowRight className="stat-arrow" size={15} />
        </button>
        <button type="button" className="stat-card" onClick={() => onNavigate("diagnostics")}>
          <span className="stat-icon stat-icon-violet">
            <HardDrive size={17} />
          </span>
          <span className="stat-copy">
            <span className="stat-label">Rede e integridade</span>
            <strong>{score ? `${score.network_safety_score}/25` : "—"}</strong>
            <small>
              {scanReport?.ping_ms != null
                ? `Latência ${scanReport.ping_ms.toFixed(1)} ms`
                : "Aguardando análise"}
            </small>
          </span>
          <ArrowRight className="stat-arrow" size={15} />
        </button>
      </section>

      <section className="dashboard-lower-grid">
        <div className="surface-card dashboard-recommendations">
          <div className="section-heading">
            <div>
              <span className="section-icon">
                <ShieldCheck size={17} />
              </span>
              <div>
                <h3>Ações recomendadas</h3>
                <p>Itens confirmados pela análise do sistema</p>
              </div>
            </div>
            {scanReport && <span className="count-badge">{actions.length}</span>}
          </div>
          {!scanReport ? (
            <div className="empty-state">
              <div className="empty-state-icon">
                <Activity size={21} />
              </div>
              <strong>Nenhuma análise executada</strong>
              <span>Os resultados e recomendações aparecerão aqui após a verificação.</span>
            </div>
          ) : actions.length === 0 && scanReport.scan_complete ? (
            <div className="empty-state empty-state-success">
              <div className="empty-state-icon">
                <CheckCircle2 size={21} />
              </div>
              <strong>Nenhuma ação pendente</strong>
              <span>A análise terminou sem encontrar itens que precisem de atenção.</span>
            </div>
          ) : actions.length === 0 ? (
            <div className="empty-state">
              <div className="empty-state-icon">
                <AlertTriangle size={21} />
              </div>
              <strong>Sem recomendações confirmadas</strong>
              <span>
                Revise as áreas que não puderam ser verificadas antes de concluir que está tudo
                certo.
              </span>
            </div>
          ) : (
            <div className="recommendation-list">
              {actions.map((action) => (
                <div className="recommendation-item" key={action.id}>
                  <div className="recommendation-mark">
                    <ArrowRight size={15} />
                  </div>
                  <div className="recommendation-copy">
                    <strong>{action.title}</strong>
                    <span>{action.detail}</span>
                  </div>
                  <span className={`pill ${action.auto_fixable ? "green" : "amber"}`}>
                    {action.auto_fixable ? "Pode aplicar" : "Revisão manual"}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="surface-card quick-access-card">
          <div className="section-heading">
            <div>
              <span className="section-icon">
                <Activity size={17} />
              </span>
              <div>
                <h3>Acesso rápido</h3>
                <p>Áreas principais do SystemPulse</p>
              </div>
            </div>
          </div>
          <div className="quick-access-list">
            <button
              type="button"
              className="quick-access-item"
              onClick={() => onNavigate("security")}
            >
              <span className="quick-access-symbol quick-access-symbol-green">
                <ShieldCheck size={17} />
              </span>
              <span>
                <strong>Segurança do Windows</strong>
                <small>Defender e Firewall</small>
              </span>
              <ArrowRight size={15} />
            </button>
            <button
              type="button"
              className="quick-access-item"
              onClick={() => onNavigate("updates")}
            >
              <span className="quick-access-symbol quick-access-symbol-blue">
                <Activity size={17} />
              </span>
              <span>
                <strong>Atualizações</strong>
                <small>Windows e drivers disponíveis</small>
              </span>
              <ArrowRight size={15} />
            </button>
            <button
              type="button"
              className="quick-access-item"
              onClick={() => onNavigate("rescue")}
            >
              <span className="quick-access-symbol quick-access-symbol-violet">
                <HardDrive size={17} />
              </span>
              <span>
                <strong>Centro de Resgate</strong>
                <small>Histórico e backups</small>
              </span>
              <ArrowRight size={15} />
            </button>
          </div>
          <div className="dashboard-footnote">
            <span className="status-dot status-dot-muted" /> Nenhuma alteração é aplicada durante a
            análise.
          </div>
        </div>
      </section>
    </div>
  );
}
