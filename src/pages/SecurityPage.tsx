import { Activity, RefreshCw, ScanSearch, Search, ShieldCheck, Wifi } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/tauri";
import type { NetworkCommunications, ProtectionOverview, TcpConnectionItem, UdpEndpointItem } from "../types";

type CommunicationTab = "tcp" | "udp";

function endpoint(address: string, port: number): string {
  return address.includes(":") ? `[${address}]:${port}` : `${address}:${port}`;
}

export function SecurityPage() {
  const [status, setStatus] = useState<ProtectionOverview | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [communications, setCommunications] = useState<NetworkCommunications | null>(null);
  const [networkError, setNetworkError] = useState<string | null>(null);
  const [networkLoading, setNetworkLoading] = useState(true);
  const [networkUpdatedAt, setNetworkUpdatedAt] = useState<number | null>(null);
  const [tab, setTab] = useState<CommunicationTab>("tcp");
  const [query, setQuery] = useState("");
  const networkRequestRunning = useRef(false);

  const refresh = useCallback(async () => setStatus(await api.getProtectionOverview()), []);

  const refreshCommunications = useCallback(async () => {
    if (networkRequestRunning.current) return;
    networkRequestRunning.current = true;
    setNetworkLoading(true);
    try {
      setCommunications(await api.getNetworkCommunications());
      setNetworkUpdatedAt(Date.now());
      setNetworkError(null);
    } catch (error) {
      setNetworkError(String(error));
    } finally {
      setNetworkLoading(false);
      networkRequestRunning.current = false;
    }
  }, []);

  useEffect(() => { void refresh().catch((error) => setMessage(String(error))); }, [refresh]);
  useEffect(() => {
    void refreshCommunications();
    const timer = window.setInterval(() => void refreshCommunications(), 5_000);
    return () => window.clearInterval(timer);
  }, [refreshCommunications]);

  const maintain = async (quickScan: boolean) => {
    const verb = quickScan ? "atualizar as assinaturas e iniciar uma verificação rápida" : "atualizar as assinaturas do Microsoft Defender";
    if (!window.confirm(`Confirma ${verb}?`)) return;
    setBusy(true); setMessage(null);
    try { setMessage(await api.runDefenderMaintenance(quickScan)); await refresh(); }
    catch (error) { setMessage(`Não foi possível executar: ${String(error)}`); }
    finally { setBusy(false); }
  };

  const stateLabel = (value: boolean | null | undefined) => value == null ? "Não avaliado" : value ? "Ativado" : "Desativado";
  const normalizedQuery = query.trim().toLowerCase();
  const filteredTcp = (communications?.tcp ?? []).filter((connection: TcpConnectionItem) =>
    !normalizedQuery || [connection.process_name, connection.pid, connection.local_address,
      connection.local_port, connection.remote_address, connection.remote_port, connection.state]
      .some((value) => String(value).toLowerCase().includes(normalizedQuery)),
  );
  const filteredUdp = (communications?.udp ?? []).filter((item: UdpEndpointItem) =>
    !normalizedQuery || [item.process_name, item.pid, item.local_address, item.local_port]
      .some((value) => String(value).toLowerCase().includes(normalizedQuery)),
  );

  return <div className="security-page">
    <section className="card">
      <div className="security-page-heading">
        <div><h2 className="card-title"><ShieldCheck size={18} color="#10b981" /> Segurança do Windows</h2><p className="card-sub">Estado do Microsoft Defender e dos perfis do Firewall.</p></div>
        <button className="btn" onClick={() => void refresh()}><RefreshCw size={14} /> Atualizar</button>
      </div>
      {status?.available ? <div className="grid-4 security-summary">
        <div className="card"><b>Antivírus</b><p>{stateLabel(status.antivirus_enabled)}</p></div>
        <div className="card"><b>Proteção em tempo real</b><p>{stateLabel(status.realtime_enabled)}</p></div>
        <div className="card"><b>Firewall ativo</b><p>{status.firewall_profiles_enabled.join(", ") || "Nenhum perfil ativo"}</p></div>
        <div className="card"><b>Assinaturas</b><p>{status.signatures_updated ? new Date(status.signatures_updated).toLocaleString() : "Não avaliado"}</p></div>
      </div> : <p className="card-sub">{status?.warning ?? "Consultando estado de segurança..."}</p>}
      {status?.warning && <p className="card-sub">{status.warning}</p>}
      <div className="security-maintenance-actions">
        <button className="btn" disabled={busy || !status?.available || status.antivirus_enabled !== true} onClick={() => void maintain(false)}><RefreshCw size={14} /> Atualizar assinaturas</button>
        <button className="btn btn-primary" disabled={busy || !status?.available || status.antivirus_enabled !== true} onClick={() => void maintain(true)}><ScanSearch size={14} /> Atualizar e verificar</button>
      </div>
      {status?.available && status.antivirus_enabled !== true && <p className="card-sub">O Microsoft Defender não está ativo como antivírus. As ações do Defender ficam desabilitadas para respeitar o provedor de segurança configurado.</p>}
      {message && <p role="status" className="card-sub">{message}</p>}
    </section>

    <section className="card network-monitor">
      <div className="network-monitor-heading">
        <div><h2 className="card-title"><Activity size={18} color="#70c9a8" /> Monitor de comunicações</h2>
          <p className="card-sub">Conexões e endpoints locais consultados no Windows a cada 5 segundos. Os dados ficam nesta tela.</p></div>
        <div className="network-live-state"><span className={`status-dot ${networkLoading ? "status-dot-pulse" : "status-dot-good"}`} />
          {networkLoading ? "Atualizando" : `Atualizado ${networkUpdatedAt ? new Date(networkUpdatedAt).toLocaleTimeString() : ""}`}
          <button className="btn" onClick={() => void refreshCommunications()} disabled={networkLoading} aria-label="Atualizar conexões"><RefreshCw size={14} /></button>
        </div>
      </div>

      <div className="network-monitor-toolbar">
        <div className="network-tabs" role="tablist" aria-label="Tipo de comunicação">
          <button role="tab" aria-selected={tab === "tcp"} className={`btn ${tab === "tcp" ? "btn-primary" : ""}`} onClick={() => setTab("tcp")}>Conexões TCP <span>{communications?.tcp.length ?? "—"}</span></button>
          <button role="tab" aria-selected={tab === "udp"} className={`btn ${tab === "udp" ? "btn-primary" : ""}`} onClick={() => setTab("udp")}>Endpoints UDP <span>{communications?.udp.length ?? "—"}</span></button>
        </div>
        <label className="network-search"><Search size={14} /><input className="input" value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Filtrar processo, PID ou endereço" /></label>
      </div>

      {networkError && <div role="status" className="network-monitor-error"><Wifi size={15} /><span>Não foi possível atualizar a consulta: {networkError}</span></div>}
      {!communications && networkLoading && <div className="empty-state"><span>Consultando conexões do Windows...</span></div>}
      {!communications && !networkLoading && networkError && <div className="empty-state"><strong>Monitor indisponível</strong><span>Confira se o serviço de rede do Windows está respondendo e tente atualizar.</span></div>}

      {communications && tab === "tcp" && <>
        <div className="network-table-scroll"><table className="data-table network-table">
          <thead><tr><th>Processo</th><th>Endereço local</th><th>Destino remoto</th><th>Estado TCP</th></tr></thead>
          <tbody>{filteredTcp.map((connection) => <tr key={`${connection.pid}-${connection.local_address}-${connection.local_port}-${connection.remote_address}-${connection.remote_port}`}>
            <td><strong>{connection.process_name}</strong><small>PID {connection.pid}</small></td>
            <td className="network-endpoint">{endpoint(connection.local_address, connection.local_port)}</td>
            <td className="network-endpoint">{endpoint(connection.remote_address, connection.remote_port)}</td>
            <td><span className={`pill ${connection.state === "Established" ? "green" : "muted"}`}>{connection.state}</span></td>
          </tr>)}
          {!filteredTcp.length && <tr><td colSpan={4} className="network-empty-row">{normalizedQuery ? "Nenhuma conexão corresponde ao filtro." : "Nenhuma conexão TCP ativa encontrada nesta amostra."}</td></tr>}
          </tbody>
        </table></div>
        <p className="network-monitor-note">Mostra conexões TCP em andamento; listeners e conexões encerradas não aparecem. O endereço remoto é o peer observado pelo Windows e não indica, sozinho, se o tráfego foi permitido por uma regra específica do Firewall.</p>
      </>}

      {communications && tab === "udp" && <>
        <div className="network-table-scroll"><table className="data-table network-table">
          <thead><tr><th>Processo</th><th>Endpoint local</th><th>Destino remoto</th><th>Leitura</th></tr></thead>
          <tbody>{filteredUdp.map((item) => <tr key={`${item.pid}-${item.local_address}-${item.local_port}`}>
            <td><strong>{item.process_name}</strong><small>PID {item.pid}</small></td>
            <td className="network-endpoint">{endpoint(item.local_address, item.local_port)}</td>
            <td className="network-unknown">Não exposto nesta consulta</td>
            <td><span className="pill muted">Socket local</span></td>
          </tr>)}
          {!filteredUdp.length && <tr><td colSpan={4} className="network-empty-row">{normalizedQuery ? "Nenhum endpoint corresponde ao filtro." : "Nenhum endpoint UDP encontrado nesta amostra."}</td></tr>}
          </tbody>
        </table></div>
        <p className="network-monitor-note">O Windows informa sockets UDP locais por processo, mas esta consulta não revela o destino remoto nem comprova tráfego ativo. Para observar peers UDP em tempo real será necessária uma fonte de eventos de rede adicional.</p>
      </>}
      <p className="network-monitor-footnote">Consulta somente leitura. Ela não altera regras do Firewall nem bloqueia conexões.</p>
    </section>
  </div>;
}
