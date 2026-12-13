import { Activity, HardDrive, RefreshCw, RotateCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, formatBytes } from "../lib/tauri";
import type { PrinterQueueItem, SystemHealthOverview } from "../types";

export function DiagnosticsPage() {
  const [data, setData] = useState<SystemHealthOverview | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [reportPreview, setReportPreview] = useState("");
  const [printers, setPrinters] = useState<PrinterQueueItem[]>([]);
  const refresh = useCallback(async () => { setBusy(true); try { setData(await api.getSystemHealth()); } catch (error) { setMessage(String(error)); } finally { setBusy(false); } }, []);
  useEffect(() => { void refresh(); }, [refresh]);
  const freePct = data?.system_volume_free_bytes != null && data.system_volume_total_bytes ? data.system_volume_free_bytes / data.system_volume_total_bytes * 100 : null;
  const prepareReport = () => {
    if (!data) return;
    setReportPreview(JSON.stringify({ generated_at: new Date().toISOString(), report_type: "SystemPulse local Windows diagnostics", diagnostics: data }, null, 2));
  };
  const downloadReport = () => {
    const blob = new Blob([reportPreview], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = "systempulse-diagnostics.json";
    link.click();
    URL.revokeObjectURL(url);
  };
  const loadPrinters = async () => {
    setBusy(true); setMessage(null);
    try { setPrinters(await api.listPrinters()); }
    catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  };
  const clearQueue = async (printer: PrinterQueueItem) => {
    if (!window.confirm("Remover os " + printer.queued_jobs + " trabalhos pendentes da fila '" + printer.name + "'? Os documentos terão de ser enviados novamente.")) return;
    setBusy(true); setMessage(null);
    try { setMessage(await api.clearPrinterQueue(printer.name)); await loadPrinters(); }
    catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  };
  return <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
    <section className="card">
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <div><h2 className="card-title"><Activity size={18} color="#38bdf8" /> Diagnóstico do Windows</h2><p className="card-sub">Leituras locais. A saúde física depende do suporte do controlador e do Windows.</p></div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn" disabled={busy} onClick={() => void refresh()}><RefreshCw size={14} /> Atualizar leitura</button>
          <button className="btn btn-primary" onClick={() => void api.openWindowsUpdate().catch((e) => setMessage(String(e)))}><RotateCw size={14} /> Abrir Windows Update</button>
          <button className="btn" disabled={!data} onClick={prepareReport}>Preparar relatório JSON</button>
        </div>
      </div>
      {data?.warning && <p className="card-sub" role="status">{data.warning}</p>}
      {message && <p className="card-sub" role="alert">{message}</p>}
      {reportPreview && <div style={{ marginTop: 12 }}><p className="card-sub">Revise o conteúdo local abaixo antes de exportar.</p><pre style={{ whiteSpace: "pre-wrap", overflowX: "auto", maxHeight: 280, padding: 12, background: "#080b10", borderRadius: 8, color: "var(--text-muted)" }}>{reportPreview}</pre><button className="btn" onClick={downloadReport}>Baixar relatório revisado</button></div>}
      <div className="grid-4" style={{ marginTop: 14 }}>
        <div className="card"><b>Espaço livre em C:</b><p>{data?.system_volume_free_bytes == null ? "Não avaliado" : formatBytes(data.system_volume_free_bytes) + " livres de " + formatBytes(data.system_volume_total_bytes ?? 0) + " (" + (freePct?.toFixed(1) ?? "?") + "%)"}</p></div>
        <div className="card"><b>Reinicialização pendente</b><p>{data?.pending_reboot == null ? "Não avaliado" : data.pending_reboot ? "Sim" : "Não detectada"}</p></div>
        <div className="card"><b>Atualização instalada mais recente</b><p>{data?.latest_hotfix_id ? data.latest_hotfix_id + " • " + (data.latest_hotfix_date ? new Date(data.latest_hotfix_date).toLocaleDateString() : "data indisponível") : "Não avaliado"}</p></div>
        <div className="card"><b>Minidumps encontrados</b><p>{data?.minidump_count == null ? "Não avaliado" : data.minidump_count}</p></div>
      </div>
    </section>
    <section className="card">
      <h3 className="card-title"><HardDrive size={16} /> Estado informado pelos discos</h3>
      {data?.disks.length ? <table className="data-table"><thead><tr><th>Unidade</th><th>Saúde</th><th>Operação</th><th>Tipo</th></tr></thead><tbody>{data.disks.map((disk, i) => <tr key={disk.name + "-" + i}><td>{disk.name}</td><td>{disk.health ?? "Não avaliado"}</td><td>{disk.operational_status ?? "Não avaliado"}</td><td>{disk.media_type ?? "Não informado"}</td></tr>)}</tbody></table> : <p className="card-sub">Nenhum estado de disco foi retornado pelo provedor de armazenamento. Isso não significa que os discos estejam saudáveis.</p>}
    </section>
    <section className="card">
      <h3 className="card-title">Eventos de falha do Windows (últimos 90 dias)</h3>
      <p className="card-sub">Eventos BugCheck (1001) e Kernel-Power (41) podem ajudar na investigação; o evento 41 sozinho não confirma uma tela azul.</p>
      {data?.recent_crash_events.length ? <ul style={{ display: "flex", flexDirection: "column", gap: 12, paddingLeft: 20 }}>{data.recent_crash_events.map((event, index) => <li key={event.event_id + "-" + index}><b>{event.source} • {event.event_id}</b><div className="card-sub">{event.occurred_at ? new Date(event.occurred_at).toLocaleString() : "Horário indisponível"}</div><p style={{ margin: "4px 0", overflowWrap: "anywhere" }}>{event.summary}</p></li>)}</ul> : <p className="card-sub">Nenhum evento relevante encontrado ou o log não está disponível.</p>}
    </section>
    <section className="card">
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}><div><h3 className="card-title">Fila de impressão</h3><p className="card-sub">A consulta é somente leitura. Limpar uma fila remove os trabalhos escolhidos da impressora.</p></div><button className="btn" disabled={busy} onClick={() => void loadPrinters()}>Consultar impressoras</button></div>
      {printers.map((printer) => <div key={printer.name} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, padding: 10, borderTop: "1px solid var(--border)" }}><div><b>{printer.name}</b><div className="card-sub">Estado: {printer.status} • Trabalhos: {printer.queued_jobs}</div></div><button className="btn" disabled={busy || printer.queued_jobs === 0} onClick={() => void clearQueue(printer)}>Limpar fila</button></div>)}
      {printers.length === 0 && <p className="card-sub">Consulte para ver impressoras instaladas.</p>}
    </section>
  </div>;
}
