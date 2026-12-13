import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Database,
  Download,
  ExternalLink,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  Wifi,
} from "lucide-react";
import { useMemo, useState } from "react";
import { formatBytes } from "../../lib/tauri";
import type {
  CandidateDownloadResult,
  CandidateInstallResult,
  CatalogSearchReport,
  DriverCandidate,
  WuaSearchOutcome,
} from "../../types";
import {
  SOURCE_TIER_FILTER_OPTIONS,
  SourceTierBadge,
  type SourceTierFilter,
  TrustVerificationBadges,
  VersionDiffDisplay,
} from "./SourceTrustBadges";

interface UpdatesTabProps {
  wua: WuaSearchOutcome;
  isElevated: boolean;
  searchingWua: boolean;
  installing: boolean;
  selectedUpdateIds: string[];
  onToggleSelect: (updateId: string, checked: boolean) => void;
  onSearchWua: () => void;
  onInstallSelected: () => void;
  catalogReport: CatalogSearchReport | null;
  searchingCatalogs: boolean;
  downloadingCandidateId: string | null;
  installingCandidateId: string | null;
  downloadedResults: Record<string, CandidateDownloadResult>;
  installedResults: Record<string, CandidateInstallResult>;
  rebootRequiredNotice: string | null;
  onSearchCatalogs: (forceRefresh: boolean) => void;
  onDownloadCandidate: (candidate: DriverCandidate) => void;
  onInstallCandidate: (candidate: DriverCandidate) => void;
}

function formatSearchedAt(iso: string): string {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) {
    return iso;
  }
  return parsed.toLocaleString("pt-BR");
}

export function UpdatesTab({
  wua,
  isElevated,
  searchingWua,
  installing,
  selectedUpdateIds,
  onToggleSelect,
  onSearchWua,
  onInstallSelected,
  catalogReport,
  searchingCatalogs,
  downloadingCandidateId,
  installingCandidateId,
  downloadedResults,
  installedResults,
  rebootRequiredNotice,
  onSearchCatalogs,
  onDownloadCandidate,
  onInstallCandidate,
}: UpdatesTabProps) {
  const [tierFilter, setTierFilter] = useState<SourceTierFilter>("all");

  const candidates = catalogReport?.candidates ?? [];

  const tierCounts = useMemo(() => {
    const counts: Record<SourceTierFilter, number> = {
      all: candidates.length,
      microsoft_catalog: 0,
      oem_official: 0,
      silicon_vendor: 0,
      windows_update: 0,
    };
    for (const c of candidates) {
      counts[c.source_tier] += 1;
    }
    return counts;
  }, [candidates]);

  const filteredCandidates = useMemo(() => {
    if (tierFilter === "all") return candidates;
    return candidates.filter((c) => c.source_tier === tierFilter);
  }, [candidates, tierFilter]);

  return (
    <div
      role="tabpanel"
      aria-label="Atualizações do Windows Update e Catálogos Oficiais"
      style={{ display: "flex", flexDirection: "column", gap: 16 }}
    >
      {/* Reboot required prominent notice */}
      {rebootRequiredNotice && (
        <div
          className="card"
          role="status"
          aria-label="Reinicialização recomendada"
          style={{
            borderColor: "rgba(245, 158, 11, 0.45)",
            background: "rgba(228, 181, 102, 0.08)",
            display: "flex",
            alignItems: "center",
            gap: 10,
          }}
        >
          <RotateCcw size={16} color="#fbbf24" />
          <div style={{ fontSize: 12.5, color: "#fde68a" }}>
            <strong>Reinicialização necessária:</strong> {rebootRequiredNotice}
          </div>
        </div>
      )}

      {/* Official Multi-Source Catalogs Section (Tiers 1-3) */}
      <section className="card" aria-label="Catálogos Oficiais Fora do Windows Update">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "flex-start",
            flexWrap: "wrap",
            gap: 12,
            marginBottom: 12,
          }}
        >
          <div>
            <h3 className="card-title">
              <ShieldCheck size={16} color="#38bdf8" /> Catálogos Oficiais Fora do Windows Update
            </h3>
            <p className="card-sub">
              Consulta multi-fonte (Microsoft Update Catalog, OEM Oficial Dell/Lenovo/HP e
              fabricantes NVIDIA/AMD/Intel) com verificação obrigatória SHA-256 e WinVerifyTrust.
            </p>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-cyan"
              onClick={() => onSearchCatalogs(false)}
              disabled={searchingCatalogs}
            >
              <Search size={14} />
              {searchingCatalogs ? "Buscando Catálogos..." : "Buscar Catálogos Oficiais"}
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => onSearchCatalogs(true)}
              disabled={searchingCatalogs}
            >
              <RefreshCw size={14} /> Forçar Atualização
            </button>
          </div>
        </div>

        {/* Cache / Offline Status Indicator */}
        {catalogReport && (
          <div
            style={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "center",
              gap: 8,
              padding: "8px 10px",
              borderRadius: 8,
              background: "rgba(15, 23, 42, 0.55)",
              border: "1px solid var(--border)",
              marginBottom: 12,
            }}
          >
            {catalogReport.cache_hit ? (
              <span className="pill amber" title="Resultado servido do cache local (TTL)">
                <Database size={11} /> Cache Local (Offline/TTL)
              </span>
            ) : (
              <span className="pill green" title="Consulta online concluída agora">
                <Wifi size={11} /> Consulta Online
              </span>
            )}
            <span className="pill muted">
              <Clock size={11} /> Consultado em: {formatSearchedAt(catalogReport.searched_at)}
            </span>
            {catalogReport.sources_queried.length > 0 && (
              <span className="card-sub" style={{ marginLeft: 4 }}>
                Fontes: {catalogReport.sources_queried.join(", ")}
              </span>
            )}
          </div>
        )}

        {/* Warnings Banner */}
        {catalogReport && catalogReport.warnings.length > 0 && (
          <div
            role="status"
            aria-label="Avisos da consulta de catálogos"
            style={{
              padding: "10px 12px",
              borderRadius: 8,
              border: "1px solid rgba(245, 158, 11, 0.35)",
              background: "rgba(228, 181, 102, 0.08)",
              marginBottom: 12,
              display: "flex",
              flexDirection: "column",
              gap: 4,
            }}
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                fontWeight: 600,
                fontSize: 12,
                color: "#fbbf24",
              }}
            >
              <AlertTriangle size={14} /> Avisos da consulta ({catalogReport.warnings.length})
            </div>
            <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12, color: "#fde68a" }}>
              {catalogReport.warnings.map((w, idx) => (
                <li key={`${idx}-${w.slice(0, 24)}`}>{w}</li>
              ))}
            </ul>
          </div>
        )}

        {/* Source Tier Filter Pills */}
        {catalogReport && (
          <fieldset
            aria-label="Filtrar candidatos por fonte"
            style={{
              border: "none",
              margin: 0,
              padding: 0,
              display: "flex",
              flexWrap: "wrap",
              gap: 6,
              marginBottom: 12,
            }}
          >
            {SOURCE_TIER_FILTER_OPTIONS.map((opt) => {
              const active = tierFilter === opt.value;
              const count = tierCounts[opt.value];
              return (
                <button
                  key={opt.value}
                  type="button"
                  aria-pressed={active}
                  className={`btn ${active ? "btn-primary" : ""}`}
                  style={{ padding: "4px 10px", fontSize: 11.5 }}
                  onClick={() => setTierFilter(opt.value)}
                >
                  {opt.label} ({count})
                </button>
              );
            })}
          </fieldset>
        )}

        {/* Candidate List */}
        {!catalogReport ? (
          <p className="card-sub">
            Clique em <strong>Buscar Catálogos Oficiais</strong> para consultar Microsoft Update
            Catalog, OEMs oficiais e fabricantes de GPU/chipset.
          </p>
        ) : filteredCandidates.length === 0 ? (
          <div className="pill muted">
            Nenhum candidato de driver encontrado para o filtro selecionado.
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {filteredCandidates.map((candidate) => {
              const downloadRes = downloadedResults[candidate.id];
              const installRes = installedResults[candidate.id];
              const isDownloading = downloadingCandidateId === candidate.id;
              const isInstalling = installingCandidateId === candidate.id;
              const isPortalOnly = candidate.install_kind === "official_portal";
              const verifiedReport = installRes?.trust_report ?? downloadRes?.trust_report ?? null;

              return (
                <div
                  key={candidate.id}
                  style={{
                    border: "1px solid var(--border)",
                    borderRadius: 10,
                    padding: "12px 14px",
                    background: "var(--bg-subtle)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 10,
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "flex-start",
                      flexWrap: "wrap",
                      gap: 10,
                    }}
                  >
                    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                      <div
                        style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}
                      >
                        <strong style={{ fontSize: 13.5 }}>{candidate.device_name}</strong>
                        <SourceTierBadge
                          tier={candidate.source_tier}
                          sourceLabel={candidate.source_label}
                        />
                        {candidate.size_bytes !== null && candidate.size_bytes > 0 && (
                          <span className="card-sub">{formatBytes(candidate.size_bytes)}</span>
                        )}
                      </div>
                      <div className="card-sub" style={{ fontFamily: "monospace", fontSize: 11 }}>
                        HWID: {candidate.matched_hwid || candidate.device_hwid}
                      </div>
                    </div>

                    <VersionDiffDisplay
                      installedVersion={candidate.installed_version}
                      candidateVersion={candidate.candidate_version}
                      candidateDate={candidate.candidate_date}
                      verdict={candidate.verdict}
                      changelogUrl={candidate.changelog_url}
                    />
                  </div>

                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      flexWrap: "wrap",
                      gap: 10,
                    }}
                  >
                    <TrustVerificationBadges
                      trustStatus={candidate.trust_status}
                      matchRank={candidate.match_rank}
                      expectedSha256={candidate.expected_sha256}
                      verifiedSha256={downloadRes?.sha256 ?? null}
                      verifiedReport={verifiedReport}
                    />

                    <div
                      style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}
                    >
                      {isPortalOnly && (
                        <a
                          href={candidate.download_url}
                          target="_blank"
                          rel="noreferrer"
                          className="btn"
                          style={{ textDecoration: "none" }}
                        >
                          Portal Oficial <ExternalLink size={13} />
                        </a>
                      )}
                      <button
                        type="button"
                        className="btn"
                        disabled={isPortalOnly || isDownloading || isInstalling}
                        title={
                          isPortalOnly
                            ? "Disponível apenas via portal oficial do fabricante"
                            : "Baixa o pacote oficial e valida SHA-256 + WinVerifyTrust"
                        }
                        onClick={() => onDownloadCandidate(candidate)}
                      >
                        <Download size={13} />
                        {isDownloading ? "Baixando e Verificando..." : "Download Verificado"}
                      </button>
                      <button
                        type="button"
                        className="btn btn-primary"
                        disabled={!isElevated || isPortalOnly || isInstalling || isDownloading}
                        title={
                          !isElevated
                            ? "Requer privilégios de Administrador para instalar drivers"
                            : isPortalOnly
                              ? "Instalação automática indisponível para links de portal oficial"
                              : "Cria backup .inf + Ponto de Restauração + valida WinVerifyTrust antes de instalar"
                        }
                        onClick={() => onInstallCandidate(candidate)}
                      >
                        <ShieldCheck size={13} />
                        {isInstalling
                          ? "Instalando com Segurança..."
                          : !isElevated
                            ? "Instalação Guiada Segura (Requer Admin)"
                            : "Instalação Guiada Segura"}
                      </button>
                    </div>
                  </div>

                  {downloadRes && (
                    <div className="card-sub" style={{ color: "#34d399" }}>
                      Download verificado salvo em{" "}
                      <code style={{ fontFamily: "monospace" }}>{downloadRes.file_path}</code>{" "}
                      (SHA-256: {downloadRes.sha256.slice(0, 12)}…)
                    </div>
                  )}

                  {installRes && (
                    <div
                      className="card-sub"
                      style={{
                        color: installRes.reboot_required ? "#fbbf24" : "#34d399",
                      }}
                    >
                      {installRes.installed
                        ? `Instalado com sucesso • Backup .inf: ${
                            installRes.backup_exported ? "Sim" : "N/A"
                          } • Ponto de Restauração: ${
                            installRes.restore_point_created ? "Criado" : "Aviso"
                          }${installRes.reboot_required ? " • Reinicialização necessária" : ""}`
                        : "Instalação não concluída."}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Existing Windows Update (WUA) Section */}
      <div className="card">
        <h3 className="card-title" style={{ marginBottom: 10 }}>
          Windows Update Agent (WUA)
        </h3>
        {wua.status === "unavailable" ? (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 12,
            }}
          >
            <span className="card-sub">{wua.reason}</span>
            <button
              type="button"
              className="btn btn-cyan"
              onClick={onSearchWua}
              disabled={searchingWua}
            >
              Consultar Agora
            </button>
          </div>
        ) : wua.updates.length === 0 ? (
          <div className="pill green">
            <CheckCircle2 size={14} /> Nenhuma oferta de driver pendente foi encontrada no Windows
            Update.
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="card-sub">
                Fonte: Windows Update. O SystemPulse cria Ponto de Restauração e exporta o `.inf`
                atual quando disponível. Ofertas sem vínculo por ID não podem ser selecionadas. O
                WUA não fornece o número da versão candidata nesta consulta; exibimos o título e a
                data sem afirmar que a versão é numericamente mais nova.
              </span>
              <button
                type="button"
                className="btn btn-primary"
                disabled={!isElevated || installing || selectedUpdateIds.length === 0}
                onClick={onInstallSelected}
              >
                <Download size={14} />
                {installing
                  ? "Instalando..."
                  : isElevated
                    ? `Instalar Selecionados (${selectedUpdateIds.length})`
                    : "Requer Admin para Instalar"}
              </button>
            </div>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Sel.</th>
                  <th>Oferta do Windows Update</th>
                  <th>Dispositivo / Vínculo</th>
                  <th>Provedor / Classe</th>
                  <th>Driver instalado</th>
                  <th>Data da oferta</th>
                  <th>Tamanho</th>
                </tr>
              </thead>
              <tbody>
                {wua.updates.map((u) => {
                  const checked = selectedUpdateIds.includes(u.update_id);
                  const isMatched = u.match_kind !== "unmatched" && Boolean(u.matched_device_name);
                  return (
                    <tr key={u.update_id}>
                      <td>
                        <input
                          type="checkbox"
                          aria-label={`Selecionar ${u.title}`}
                          checked={checked}
                          disabled={!isMatched || installing}
                          onChange={(e) => onToggleSelect(u.update_id, e.target.checked)}
                        />
                      </td>
                      <td style={{ fontWeight: 600 }}>{u.title}</td>
                      <td>
                        {u.matched_device_name ?? u.driver_model}
                        <div className="card-sub">
                          {u.match_kind === "hardware_id"
                            ? "Hardware ID compatível"
                            : u.match_kind === "compatible_id"
                              ? "Compatible ID compatível"
                              : "Sem correspondência local — bloqueado"}
                        </div>
                      </td>
                      <td className="card-sub">
                        {u.driver_provider || u.driver_manufacturer} • {u.driver_class}
                      </td>
                      <td className="card-sub">
                        {u.matched_device_driver_version ?? "Versão não detectada"}
                        {u.matched_device_driver_date ? ` • ${u.matched_device_driver_date}` : ""}
                      </td>
                      <td>{u.driver_ver_date || "-"}</td>
                      <td>{formatBytes(u.max_download_bytes)}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
