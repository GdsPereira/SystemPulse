import { Download, RefreshCw, RotateCw } from "lucide-react";
import { useState } from "react";
import { api, formatBytes } from "../lib/tauri";
import type { WindowsUpdateItem } from "../types";

export function UpdatesPage() {
  const [items, setItems] = useState<WindowsUpdateItem[]>([]);
  const [scanned, setScanned] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const search = async () => { setBusy(true); setMessage(null); try { setItems(await api.searchWindowsUpdates()); setScanned(true); } catch (error) { setMessage(String(error)); } finally { setBusy(false); } };
  const install = async (item: WindowsUpdateItem) => {
    const size = item.size_bytes ? " Tamanho estimado: " + formatBytes(item.size_bytes) + "." : "";
    if (!window.confirm("Instalar esta atualização do Windows?\n\n" + item.title + size + "\n\nA atualização vem do Windows Update e pode exigir reinicialização.")) return;
    setBusy(true); setMessage(null);
    try {
      const result = await api.installWindowsUpdate(item.update_id);
      const outcome = result.result_code === 3 ? " Concluída com avisos do Windows." : " Instalada com sucesso.";
      setMessage(result.message + outcome + (result.reboot_required ? " Reinicialização necessária." : ""));
      await search();
    }
    catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  };
  return <div style={{ display: "flex", flexDirection: "column", gap: 16 }}><section className="card">
    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
      <div><h2 className="card-title"><RotateCw size={18} color="#38bdf8" /> Atualizações do Windows</h2><p className="card-sub">Busca e instalação usam o Windows Update Agent oficial. Instalação individual exige confirmação.</p></div>
      <button className="btn" disabled={busy} onClick={() => void search()}><RefreshCw size={14} /> {busy ? "Consultando..." : "Verificar atualizações"}</button>
    </div>
    {message && <p className="card-sub" role="status">{message}</p>}
    {scanned && items.length === 0 && <p className="card-sub">Nenhuma atualização aplicável foi encontrada pelo Windows Update.</p>}
    {items.map((item) => <div key={item.update_id} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, padding: 12, borderTop: "1px solid var(--border)" }}>
      <div><b>{item.title}</b><div className="card-sub">{item.kb_ids.length ? item.kb_ids.map((id) => "KB" + id).join(", ") + " • " : ""}{formatBytes(item.size_bytes)}{item.mandatory ? " • Obrigatória" : ""}{item.downloaded ? " • Baixada" : ""}</div></div>
      <button className="btn btn-primary" disabled={busy} onClick={() => void install(item)}><Download size={14} /> Instalar</button>
    </div>)}
  </section></div>;
}
