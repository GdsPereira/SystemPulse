import {
  ArrowRight,
  Building2,
  Cpu,
  ExternalLink,
  Fingerprint,
  Globe,
  Hash,
  ShieldAlert,
  ShieldCheck,
  ShieldX,
} from "lucide-react";
import type {
  DriverCandidateVerdict,
  DriverSourceTier,
  HwidMatchRank,
  TrustStatus,
  TrustVerificationReport,
} from "../../types";

export type SourceTierFilter = "all" | DriverSourceTier;

export const SOURCE_TIER_FILTER_OPTIONS: ReadonlyArray<{
  value: SourceTierFilter;
  label: string;
}> = [
  { value: "all", label: "Todos" },
  { value: "microsoft_catalog", label: "Microsoft Catalog" },
  { value: "oem_official", label: "OEM Oficial" },
  { value: "silicon_vendor", label: "NVIDIA / AMD / Intel" },
  { value: "windows_update", label: "Windows Update" },
];

interface SourceTierBadgeProps {
  tier: DriverSourceTier;
  sourceLabel?: string;
}

export function SourceTierBadge({ tier, sourceLabel }: SourceTierBadgeProps) {
  switch (tier) {
    case "microsoft_catalog":
      return (
        <span className="pill sky" title={sourceLabel || "Microsoft Update Catalog"}>
          <Globe size={11} /> Microsoft Catalog
        </span>
      );
    case "oem_official":
      return (
        <span className="pill green" title={sourceLabel || "Catálogo OEM Oficial"}>
          <Building2 size={11} />{" "}
          {sourceLabel && !sourceLabel.toLowerCase().includes("oem oficial")
            ? `OEM Oficial • ${sourceLabel}`
            : "OEM Oficial"}
        </span>
      );
    case "silicon_vendor": {
      const cleaned = sourceLabel?.trim();
      const label = cleaned
        ? cleaned.toLowerCase().startsWith("vendor:")
          ? cleaned
          : `Vendor: ${cleaned}`
        : "Vendor: NVIDIA/AMD/Intel";
      return (
        <span className="pill amber" title={sourceLabel || "Fabricante de silício"}>
          <Cpu size={11} /> {label}
        </span>
      );
    }
    case "windows_update":
      return (
        <span className="pill green" title={sourceLabel || "Windows Update"}>
          <Globe size={11} /> Windows Update
        </span>
      );
  }
}

interface TrustVerificationBadgesProps {
  trustStatus: TrustStatus;
  matchRank: HwidMatchRank;
  expectedSha256: string | null;
  verifiedSha256?: string | null;
  verifiedReport?: TrustVerificationReport | null;
}

function renderTrustPill(status: TrustStatus, report?: TrustVerificationReport | null) {
  const effectiveStatus = report?.status ?? status;
  const signerSuffix = report?.signer ? ` (${report.signer})` : "";
  const title = report?.detail;

  switch (effectiveStatus) {
    case "verified":
      return (
        <span className="pill green" title={title || "Assinatura verificada via WinVerifyTrust"}>
          <ShieldCheck size={11} /> WHQL / WinVerifyTrust{signerSuffix}
        </span>
      );
    case "unsigned":
      return (
        <span
          className="pill amber"
          title={title || "Assinatura Authenticode será validada via WinVerifyTrust no download"}
        >
          <ShieldAlert size={11} /> WinVerifyTrust (pendente)
        </span>
      );
    case "untrusted":
      return (
        <span className="pill red" title={title || "Assinatura rejeitada pelo WinVerifyTrust"}>
          <ShieldX size={11} /> Assinatura Não Confiável
        </span>
      );
    case "error":
      return (
        <span className="pill red" title={title || "Erro ao verificar assinatura"}>
          <ShieldX size={11} /> Erro de Verificação
        </span>
      );
  }
}

function renderHwidRankPill(rank: HwidMatchRank) {
  switch (rank) {
    case "exact_subsys_rev":
      return (
        <span className="pill green" title="Correspondência exata por VEN + DEV + SUBSYS + REV">
          <Fingerprint size={11} /> HWID Exato
        </span>
      );
    case "subsys":
      return (
        <span className="pill sky" title="Correspondência por VEN + DEV + SUBSYS">
          <Fingerprint size={11} /> HWID SUBSYS
        </span>
      );
    case "vendor_device":
      return (
        <span className="pill sky" title="Correspondência por VEN + DEV">
          <Fingerprint size={11} /> HWID VEN/DEV
        </span>
      );
    case "compatible_id":
      return (
        <span className="pill amber" title="Correspondência por Compatible ID">
          <Fingerprint size={11} /> Compatible ID
        </span>
      );
    case "no_match":
      return (
        <span className="pill red" title="Sem correspondência de Hardware ID local">
          <Fingerprint size={11} /> Sem vínculo HWID
        </span>
      );
  }
}

export function TrustVerificationBadges({
  trustStatus,
  matchRank,
  expectedSha256,
  verifiedSha256,
  verifiedReport,
}: TrustVerificationBadgesProps) {
  const hash = verifiedSha256 ?? expectedSha256;

  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
      {renderTrustPill(trustStatus, verifiedReport)}
      {hash && (
        <span className={`pill ${verifiedSha256 ? "green" : "sky"}`} title={`SHA-256: ${hash}`}>
          <Hash size={11} /> {verifiedSha256 ? "SHA-256 Verificado" : "SHA-256"}
        </span>
      )}
      {renderHwidRankPill(matchRank)}
    </div>
  );
}

interface VersionDiffDisplayProps {
  installedVersion: string;
  candidateVersion: string;
  candidateDate: string;
  verdict: DriverCandidateVerdict;
  changelogUrl: string | null;
}

function renderVerdictPill(verdict: DriverCandidateVerdict) {
  switch (verdict) {
    case "upgrade":
      return <span className="pill green">Atualização</span>;
    case "same":
      return <span className="pill muted">Mesma versão</span>;
    case "older":
      return <span className="pill amber">Mais antiga</span>;
    case "incompatible_arch":
      return <span className="pill red">Arquitetura incompatível</span>;
  }
}

export function VersionDiffDisplay({
  installedVersion,
  candidateVersion,
  candidateDate,
  verdict,
  changelogUrl,
}: VersionDiffDisplayProps) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 6,
          flexWrap: "wrap",
          fontSize: 12.5,
        }}
      >
        <span className="card-sub" style={{ fontFamily: "monospace" }}>
          {installedVersion || "N/D"}
        </span>
        <ArrowRight size={12} color="#38bdf8" aria-hidden="true" />
        <strong style={{ fontFamily: "monospace", color: "#e7eef5" }}>
          {candidateVersion || "N/D"}
        </strong>
        {renderVerdictPill(verdict)}
      </div>
      <div
        className="card-sub"
        style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}
      >
        <span>Data: {candidateDate || "N/D"}</span>
        {changelogUrl && (
          <a
            href={changelogUrl}
            target="_blank"
            rel="noreferrer"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 3,
              color: "#7dd3fc",
              textDecoration: "none",
            }}
          >
            Changelog <ExternalLink size={11} />
          </a>
        )}
      </div>
    </div>
  );
}
