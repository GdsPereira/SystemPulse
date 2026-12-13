import { Cpu, ExternalLink, RefreshCw, Search } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { DevicesTab } from "../components/drivers/DevicesTab";
import { RuntimesTab } from "../components/drivers/RuntimesTab";
import { UpdatesTab } from "../components/drivers/UpdatesTab";
import { useToast } from "../components/ToastProvider";
import { api } from "../lib/tauri";
import type {
  CandidateDownloadResult,
  CandidateInstallResult,
  CatalogSearchReport,
  DriverCandidate,
  DriverSuiteSnapshot,
  PnpDeviceInfo,
} from "../types";

interface DriversPageProps {
  isElevated: boolean;
}

type DriversTab = "updates" | "devices" | "runtimes";

function toErrorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function DriversPage({ isElevated }: DriversPageProps) {
  const toast = useToast();
  const confirm = useConfirm();

  const [snap, setSnap] = useState<DriverSuiteSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [searchingWua, setSearchingWua] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [exportingDeviceId, setExportingDeviceId] = useState<string | null>(null);
  const [installingRuntimeId, setInstallingRuntimeId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selectedUpdateIds, setSelectedUpdateIds] = useState<string[]>([]);
  const [tab, setTab] = useState<DriversTab>("updates");
  const [catalogReport, setCatalogReport] = useState<CatalogSearchReport | null>(null);
  const [searchingCatalogs, setSearchingCatalogs] = useState(false);
  const [downloadingCandidateId, setDownloadingCandidateId] = useState<string | null>(null);
  const [installingCandidateId, setInstallingCandidateId] = useState<string | null>(null);
  const [downloadedResults, setDownloadedResults] = useState<
    Record<string, CandidateDownloadResult>
  >({});
  const [installedResults, setInstalledResults] = useState<Record<string, CandidateInstallResult>>(
    {},
  );
  const [rebootRequiredNotice, setRebootRequiredNotice] = useState<string | null>(null);

  const loadLocal = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.scanDrivers(false);
      setSnap(res);
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setLoading(false);
    }
  }, [toast]);

  useEffect(() => {
    void loadLocal();
  }, [loadLocal]);

  const handleSearchWua = async () => {
    if (searchingWua) return;
    setSearchingWua(true);
    toast.info("Consultando Windows Update Agent (WHQL)... pode levar até 20 segundos.");
    try {
      const res = await api.scanDrivers(true);
      setSnap(res);
      if (res.wua.status === "ok") {
        setSelectedUpdateIds([]);
        if (res.wua.updates.length > 0) {
          toast.success(
            `${res.wua.updates.length} oferta(s) encontrada(s) no Windows Update; selecione apenas as vinculadas a um dispositivo local.`,
          );
        } else {
          toast.info("Nenhum driver pendente encontrado no Windows Update.");
        }
      } else {
        toast.warning(`WUA indisponível: ${res.wua.reason}`);
      }
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setSearchingWua(false);
    }
  };

  const handleInstallSelected = async () => {
    if (snap?.wua.status !== "ok" || selectedUpdateIds.length === 0 || installing) return;

    const accepted = await confirm({
      title: "Instalar drivers selecionados?",
      description: `O SystemPulse criará um Ponto de Restauração, exportará backups .inf disponíveis e instalará ${selectedUpdateIds.length} oferta(s) do Windows Update.`,
      confirmLabel: "Instalar",
      variant: "default",
    });
    if (!accepted) return;

    setInstalling(true);
    toast.info("Criando Ponto de Restauração, exportando backups .inf e instalando...");
    try {
      const matchedInfs = snap.wua.updates
        .filter((u) => selectedUpdateIds.includes(u.update_id))
        .map((u) => u.matched_inf_name)
        .filter((x): x is string => Boolean(x));
      const res = await api.installWuaDrivers(selectedUpdateIds, matchedInfs);
      toast.success(
        `Instalados: ${res.installed_count} | Backups .inf: ${res.backups_exported}${
          res.reboot_required ? " | REINICIALIZAÇÃO RECOMENDADA" : ""
        }`,
      );
      await handleSearchWua();
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setInstalling(false);
    }
  };

  const handleExportDevice = async (device: PnpDeviceInfo) => {
    if (exportingDeviceId === device.id) return;
    setExportingDeviceId(device.id);
    try {
      const manifest = await api.exportDriverBackup({
        deviceName: device.name,
        hardwareId: device.hardware_ids[0] ?? "",
        infName: device.inf_name,
        driverVersion: device.driver_version,
        driverDate: device.driver_date,
      });
      toast.success(
        `Backup salvo em Centro de Resgate: ${manifest.device_name} (${manifest.inf_name})`,
      );
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setExportingDeviceId((prev) => (prev === device.id ? null : prev));
    }
  };

  const handleInstallRuntime = async (wingetId: string) => {
    if (installingRuntimeId === wingetId) return;
    setInstallingRuntimeId(wingetId);
    toast.info(`Executando winget para '${wingetId}' em segundo plano...`);
    try {
      const msg = await api.installRuntime(wingetId);
      toast.success(msg);
      await loadLocal();
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setInstallingRuntimeId((prev) => (prev === wingetId ? null : prev));
    }
  };

  const handleToggleSelect = (updateId: string, checked: boolean) => {
    setSelectedUpdateIds((prev) =>
      checked ? [...prev, updateId] : prev.filter((id) => id !== updateId),
    );
  };

  const handleSearchCatalogs = async (forceRefresh = false) => {
    if (searchingCatalogs) return;
    setSearchingCatalogs(true);
    toast.info(
      forceRefresh
        ? "Atualizando catálogos oficiais (ignorando cache local)..."
        : "Consultando catálogos oficiais (Microsoft Catalog, OEM, NVIDIA/AMD/Intel)...",
    );
    try {
      const report = await api.searchDriverCatalogs(true, forceRefresh);
      setCatalogReport(report);
      if (report.candidates.length > 0) {
        toast.success(
          `${report.candidates.length} candidato(s) encontrado(s)${
            report.cache_hit ? " (cache local)" : ""
          }.`,
        );
      } else {
        toast.info("Nenhum candidato adicional encontrado nos catálogos oficiais.");
      }
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setSearchingCatalogs(false);
    }
  };

  const handleDownloadCandidate = async (candidate: DriverCandidate) => {
    if (downloadingCandidateId === candidate.id) return;
    setDownloadingCandidateId(candidate.id);
    toast.info(`Baixando e verificando assinatura WinVerifyTrust de ${candidate.device_name}...`);
    try {
      const result = await api.downloadDriverCandidate(candidate);
      setDownloadedResults((prev) => ({ ...prev, [candidate.id]: result }));
      toast.success(
        `Download verificado concluído (${result.trust_report.signer ?? "WinVerifyTrust OK"}): ${result.file_path}`,
      );
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setDownloadingCandidateId((prev) => (prev === candidate.id ? null : prev));
    }
  };

  const handleInstallCandidate = async (candidate: DriverCandidate) => {
    if (!isElevated || installingCandidateId === candidate.id) return;

    const accepted = await confirm({
      title: `Instalação Guiada Segura — ${candidate.device_name}?`,
      description: `Antes de instalar a versão ${candidate.candidate_version} (${candidate.source_label}), o SystemPulse executará: (1) verificação obrigatória de integridade SHA-256 e assinatura digital WinVerifyTrust, (2) backup do driver .inf atual e (3) criação de um Ponto de Restauração do Windows.`,
      confirmLabel: "Instalar com Segurança",
      variant: "default",
    });
    if (!accepted) return;

    setInstallingCandidateId(candidate.id);
    toast.info(
      `Executando instalação segura de ${candidate.device_name} (WinVerifyTrust + backup .inf + Ponto de Restauração)...`,
    );
    try {
      const result = await api.installDriverCandidate(candidate);
      setInstalledResults((prev) => ({ ...prev, [candidate.id]: result }));
      if (result.reboot_required) {
        setRebootRequiredNotice(
          `O driver "${candidate.device_name}" (${candidate.candidate_version}) foi instalado e requer reinicialização do Windows para entrar em vigor.`,
        );
        toast.warning(
          `${candidate.device_name} instalado com sucesso — REINICIALIZAÇÃO NECESSÁRIA.`,
        );
      } else {
        toast.success(
          `${candidate.device_name} (${candidate.candidate_version}) instalado com segurança.`,
        );
      }
    } catch (e) {
      toast.error(toErrorMessage(e));
    } finally {
      setInstallingCandidateId((prev) => (prev === candidate.id ? null : prev));
    }
  };

  const filteredDevices = useMemo(() => {
    if (!snap) return [];
    const q = query.trim().toLowerCase();
    if (!q) return snap.devices;
    return snap.devices.filter(
      (d) =>
        d.name.toLowerCase().includes(q) ||
        d.manufacturer.toLowerCase().includes(q) ||
        d.class_name.toLowerCase().includes(q) ||
        d.inf_name.toLowerCase().includes(q),
    );
  }, [snap, query]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div
        className="card"
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: 12,
        }}
      >
        <div>
          <h2 className="card-title" style={{ fontSize: 17 }}>
            <Cpu size={18} color="#38bdf8" /> Drivers do Windows Update & Game Runtimes
          </h2>
          <p className="card-sub">
            Inventário PnP nativo via SetupAPI. As ofertas vêm do Windows Update; o vínculo é
            confirmado por Hardware ID/Compatible ID. A assinatura do pacote é validada pelo Windows
            durante a instalação.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={() => void loadLocal()} disabled={loading}>
            <RefreshCw size={14} /> Re-ler PnP Local
          </button>
          <button
            type="button"
            className="btn btn-cyan"
            onClick={() => void handleSearchWua()}
            disabled={searchingWua}
          >
            <Search size={14} />
            {searchingWua ? "Buscando no Windows Update..." : "Buscar drivers no Windows Update"}
          </button>
        </div>
      </div>

      {/* GPU Vendor Cards */}
      {snap && snap.gpu_summaries.length > 0 && (
        <div className="grid-2">
          {snap.gpu_summaries.map((g, i) => (
            <div
              key={`${g.adapter_name}-${g.inf_name}-${i}`}
              className="card"
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 10,
              }}
            >
              <div>
                <div style={{ fontWeight: 700, fontSize: 14 }}>{g.adapter_name}</div>
                <div className="card-sub">
                  Fabricante: {g.vendor} • Versão: <b>{g.driver_version || "N/D"}</b> • Data:{" "}
                  {g.driver_date || "N/D"} • INF: {g.inf_name}
                </div>
              </div>
              <a
                href={g.official_portal_url}
                target="_blank"
                rel="noreferrer"
                className="btn"
                style={{ textDecoration: "none" }}
              >
                Portal Oficial <ExternalLink size={13} />
              </a>
            </div>
          ))}
        </div>
      )}

      {/* Sub-navigation tabs */}
      <div role="tablist" aria-label="Seções de drivers" style={{ display: "flex", gap: 8 }}>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "updates"}
          className={`btn ${tab === "updates" ? "btn-primary" : ""}`}
          onClick={() => setTab("updates")}
        >
          Atualizações WU ({snap?.wua.status === "ok" ? snap.wua.updates.length : 0})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "devices"}
          className={`btn ${tab === "devices" ? "btn-primary" : ""}`}
          onClick={() => setTab("devices")}
        >
          Dispositivos PnP ({snap?.total_devices ?? 0})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "runtimes"}
          className={`btn ${tab === "runtimes" ? "btn-primary" : ""}`}
          onClick={() => setTab("runtimes")}
        >
          Game Runtimes ({snap?.missing_runtimes_count ?? 0} ausentes)
        </button>
      </div>

      {tab === "updates" && snap && (
        <UpdatesTab
          wua={snap.wua}
          isElevated={isElevated}
          searchingWua={searchingWua}
          installing={installing}
          selectedUpdateIds={selectedUpdateIds}
          onToggleSelect={handleToggleSelect}
          onSearchWua={() => void handleSearchWua()}
          onInstallSelected={() => void handleInstallSelected()}
          catalogReport={catalogReport}
          searchingCatalogs={searchingCatalogs}
          downloadingCandidateId={downloadingCandidateId}
          installingCandidateId={installingCandidateId}
          downloadedResults={downloadedResults}
          installedResults={installedResults}
          rebootRequiredNotice={rebootRequiredNotice}
          onSearchCatalogs={(forceRefresh) => void handleSearchCatalogs(forceRefresh)}
          onDownloadCandidate={(candidate) => void handleDownloadCandidate(candidate)}
          onInstallCandidate={(candidate) => void handleInstallCandidate(candidate)}
        />
      )}

      {tab === "devices" && snap && (
        <DevicesTab
          devices={filteredDevices}
          totalDevices={snap.total_devices}
          query={query}
          exportingDeviceId={exportingDeviceId}
          onQueryChange={setQuery}
          onExportDevice={(device) => void handleExportDevice(device)}
        />
      )}

      {tab === "runtimes" && snap && (
        <RuntimesTab
          runtimes={snap.runtimes}
          installingRuntimeId={installingRuntimeId}
          onInstallRuntime={(wingetId) => void handleInstallRuntime(wingetId)}
        />
      )}
    </div>
  );
}
