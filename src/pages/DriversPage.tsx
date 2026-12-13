import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  RefreshCw,
  Search,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, formatBytes } from "../lib/tauri";
import type { DriverSuiteSnapshot, PnpDeviceInfo } from "../types";

interface DriversPageProps {
  isElevated: boolean;
}

export function DriversPage({ isElevated }: DriversPageProps) {
  const [snap, setSnap] = useState<DriverSuiteSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [searchingWua, setSearchingWua] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [exportingDeviceId, setExportingDeviceId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selectedUpdateIds, setSelectedUpdateIds] = useState<string[]>([]);
  const [tab, setTab] = useState<"updates" | "devices" | "runtimes">("updates");

  const loadLocal = async () => {
    setLoading(true);
    try {
      const res = await api.scanDrivers(false);
      setSnap(res);
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadLocal();
  }, []);

  const handleSearchWua = async () => {
    setSearchingWua(true);
    setStatusMsg("Consultando Windows Update Agent (WHQL)... pode levar até 20 segundos.");
    try {
      const res = await api.scanDrivers(true);
      setSnap(res);
      if (res.wua.status === "ok") {
        setSelectedUpdateIds([]);
        setStatusMsg(
          res.wua.updates.length > 0
            ? `${res.wua.updates.length} oferta(s) encontrada(s) no Windows Update; selecione apenas as vinculadas a um dispositivo local.`
            : "Nenhum driver pendente encontrado no Windows Update."
        );
      } else {
        setStatusMsg(`WUA indisponível: ${res.wua.reason}`);
      }
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setSearchingWua(false);
    }
  };

  const handleInstallSelected = async () => {
    if (!snap || snap.wua.status !== "ok" || selectedUpdateIds.length === 0) return;
    setInstalling(true);
    setStatusMsg("Criando Ponto de Restauração, exportando backups .inf e instalando...");
    try {
      const matchedInfs = snap.wua.updates
        .filter((u) => selectedUpdateIds.includes(u.update_id))
        .map((u) => u.matched_inf_name)
        .filter((x): x is string => Boolean(x));
      const res = await api.installWuaDrivers(selectedUpdateIds, matchedInfs);
      setStatusMsg(
        `Instalados: ${res.installed_count} | Backups .inf: ${res.backups_exported}${
          res.reboot_required ? " | REINICIALIZAÇÃO RECOMENDADA" : ""
        }`
      );
      await handleSearchWua();
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setInstalling(false);
    }
  };

  const handleExportDevice = async (device: PnpDeviceInfo) => {
    setExportingDeviceId(device.id);
    try {
      const m = await api.exportDriverBackup({
        deviceName: device.name,
        hardwareId: device.hardware_ids[0] ?? "",
        infName: device.inf_name,
        driverVersion: device.driver_version,
        driverDate: device.driver_date,
      });
      setStatusMsg(`Backup salvo em Centro de Resgate: ${m.device_name} (${m.inf_name})`);
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setExportingDeviceId((prev) => (prev === device.id ? null : prev));
    }
  };

  const handleInstallRuntime = async (wingetId: string) => {
    setStatusMsg(`Executando winget para '${wingetId}' em segundo plano...`);
    try {
      const msg = await api.installRuntime(wingetId);
      setStatusMsg(msg);
      await loadLocal();
    } catch (e) {
      setStatusMsg(String(e));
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
        d.inf_name.toLowerCase().includes(q)
    );
  }, [snap, query]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2 className="card-title" style={{ fontSize: 17 }}>
            <Cpu size={18} color="#38bdf8" /> Drivers do Windows Update & Game Runtimes
          </h2>
          <p className="card-sub">
            Inventário PnP nativo via SetupAPI. As ofertas vêm do Windows Update; o vínculo é confirmado por Hardware ID/Compatible ID. A assinatura do pacote é validada pelo Windows durante a instalação.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn" onClick={loadLocal} disabled={loading}>
            <RefreshCw size={14} /> Re-ler PnP Local
          </button>
          <button
            className="btn btn-cyan"
            onClick={handleSearchWua}
            disabled={searchingWua}
          >
            <Search size={14} />
            {searchingWua ? "Buscando no Windows Update..." : "Buscar drivers no Windows Update"}
          </button>
        </div>
      </div>

      {statusMsg && (
        <div className="toast-banner">
          <span>{statusMsg}</span>
          <button className="btn" style={{ padding: "3px 8px" }} onClick={() => setStatusMsg(null)}>
            OK
          </button>
        </div>
      )}

      {/* GPU Vendor Cards */}
      {snap && snap.gpu_summaries.length > 0 && (
        <div className="grid-2">
          {snap.gpu_summaries.map((g, i) => (
            <div key={i} className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
              <div>
                <div style={{ fontWeight: 700, fontSize: 14 }}>{g.adapter_name}</div>
                <div className="card-sub">
                  Fabricante: {g.vendor} • Versão: <b>{g.driver_version || "N/D"}</b> • Data: {g.driver_date || "N/D"} • INF: {g.inf_name}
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
      <div style={{ display: "flex", gap: 8 }}>
        <button
          className={`btn ${tab === "updates" ? "btn-primary" : ""}`}
          onClick={() => setTab("updates")}
        >
          Atualizações WU ({snap?.wua.status === "ok" ? snap.wua.updates.length : 0})
        </button>
        <button
          className={`btn ${tab === "devices" ? "btn-primary" : ""}`}
          onClick={() => setTab("devices")}
        >
          Dispositivos PnP ({snap?.total_devices ?? 0})
        </button>
        <button
          className={`btn ${tab === "runtimes" ? "btn-primary" : ""}`}
          onClick={() => setTab("runtimes")}
        >
          Game Runtimes ({snap?.missing_runtimes_count ?? 0} ausentes)
        </button>
      </div>

      {tab === "updates" && snap && (
        <div className="card">
          {snap.wua.status === "unavailable" ? (
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
              <span className="card-sub">{snap.wua.reason}</span>
              <button className="btn btn-cyan" onClick={handleSearchWua} disabled={searchingWua}>
                Consultar Agora
              </button>
            </div>
          ) : snap.wua.updates.length === 0 ? (
            <div className="pill green">
                <CheckCircle2 size={14} /> Nenhuma oferta de driver pendente foi encontrada no Windows Update.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span className="card-sub">
                  Fonte: Windows Update. O SystemPulse cria Ponto de Restauração e exporta o `.inf` atual quando disponível. Ofertas sem vínculo por ID não podem ser selecionadas. O WUA não fornece o número da versão candidata nesta consulta; exibimos o título e a data sem afirmar que a versão é numericamente mais nova.
                </span>
                <button
                  className="btn btn-primary"
                  disabled={!isElevated || installing || selectedUpdateIds.length === 0}
                  onClick={handleInstallSelected}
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
                  {snap.wua.updates.map((u) => {
                    const checked = selectedUpdateIds.includes(u.update_id);
                    const isMatched = u.match_kind !== "unmatched" && Boolean(u.matched_device_name);
                    return (
                      <tr key={u.update_id}>
                        <td>
                          <input
                            type="checkbox"
                            checked={checked}
                            disabled={!isMatched || installing}
                            onChange={(e) => {
                              setSelectedUpdateIds((prev) =>
                                e.target.checked
                                  ? [...prev, u.update_id]
                                  : prev.filter((id) => id !== u.update_id)
                              );
                            }}
                          />
                        </td>
                        <td style={{ fontWeight: 600 }}>{u.title}</td>
                        <td>
                          {u.matched_device_name ?? u.driver_model}
                          <div className="card-sub">
                            {u.match_kind === "hardware_id" ? "Hardware ID compatível" : u.match_kind === "compatible_id" ? "Compatible ID compatível" : "Sem correspondência local — bloqueado"}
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
      )}

      {tab === "devices" && snap && (
        <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
            <input
              className="input"
              style={{ width: 320 }}
              placeholder="Filtrar por dispositivo, classe, fabricante ou .inf..."
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <span className="card-sub">
              Mostrando {filteredDevices.length} de {snap.total_devices} dispositivos PnP
            </span>
          </div>
          <div style={{ maxHeight: 420, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Status</th>
                  <th>Dispositivo</th>
                  <th>Classe</th>
                  <th>Versão / Data</th>
                  <th>INF</th>
                  <th>Backup</th>
                </tr>
              </thead>
              <tbody>
                {filteredDevices.map((d) => (
                  <tr key={d.id}>
                    <td>
                      {d.status === "problem" ? (
                        <span className="pill red">
                          <AlertTriangle size={12} /> Erro {d.problem_code}
                        </span>
                      ) : d.status === "generic_inbox" ? (
                        <span className="pill amber">Genérico</span>
                      ) : (
                        <span className="pill green">OK</span>
                      )}
                    </td>
                    <td>
                      <div style={{ fontWeight: 600 }}>{d.name}</div>
                      <div className="card-sub">{d.provider_name || d.manufacturer}</div>
                    </td>
                    <td>{d.class_name}</td>
                    <td className="card-sub">
                      {d.driver_version || "-"} <br /> {d.driver_date || ""}
                    </td>
                    <td>
                      <span className={`pill ${d.is_oem_inf ? "sky" : "muted"}`}>
                        {d.inf_name || "-"}
                      </span>
                    </td>
                    <td>
                      {d.is_oem_inf ? (
                        <button
                          className="btn"
                          style={{ padding: "4px 8px", fontSize: 11.5 }}
                          disabled={exportingDeviceId === d.id}
                          onClick={() => handleExportDevice(d)}
                        >
                          <Archive size={12} />{" "}
                          {exportingDeviceId === d.id ? "Exportando..." : "Exportar .INF"}
                        </button>
                      ) : (
                        <span className="card-sub">In-box MS</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === "runtimes" && snap && (
        <div className="card">
          <table className="data-table">
            <thead>
              <tr>
                <th>Componente Gamer</th>
                <th>Status</th>
                <th>Versão</th>
                <th>Finalidade</th>
                <th>Ação</th>
              </tr>
            </thead>
            <tbody>
              {snap.runtimes.map((rt) => (
                <tr key={rt.id}>
                  <td style={{ fontWeight: 600 }}>{rt.name}</td>
                  <td>
                    {rt.installed ? (
                      <span className="pill green">Instalado</span>
                    ) : (
                      <span className="pill red">Ausente</span>
                    )}
                  </td>
                  <td className="card-sub">{rt.version ?? "Não detectado"}</td>
                  <td className="card-sub">{rt.description}</td>
                  <td>
                    <button
                      className={`btn ${rt.installed ? "" : "btn-primary"}`}
                      style={{ padding: "5px 10px" }}
                      onClick={() => handleInstallRuntime(rt.winget_id)}
                    >
                      {rt.installed ? "Verificar/Atualizar" : "Instalar via Winget"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
