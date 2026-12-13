import { Download, PackageCheck, RefreshCw, Upload } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/tauri";

export function SoftwarePage() {
  const [report, setReport] = useState("");
  const [packageId, setPackageId] = useState("");
  const [installed, setInstalled] = useState("");
  const [backup, setBackup] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const scan = async () => { setBusy(true); setError(null); try { setReport(await api.listWingetUpgrades()); } catch (e) { setError(String(e)); } finally { setBusy(false); } };
  const upgrade = async () => {
    const id = packageId.trim();
    if (!id || !window.confirm("Confirma atualizar somente o pacote \"" + id + "\" pelo winget?")) return;
    setBusy(true); setError(null);
    try { setReport(await api.upgradeWingetPackage(id)); setPackageId(""); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const loadInstalled = async () => {
    setBusy(true); setError(null);
    try { setInstalled(await api.listWingetPackages()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const install = async () => {
    const id = packageId.trim();
    if (!id || !window.confirm("Confirma instalar o pacote \"" + id + "\" pelo winget?")) return;
    setBusy(true); setError(null);
    try { setReport(await api.installWingetPackage(id)); setPackageId(""); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const uninstall = async () => {
    const id = packageId.trim();
    if (!id || !window.confirm("Confirma desinstalar o pacote \"" + id + "\"? Esta ação remove o aplicativo.")) return;
    setBusy(true); setError(null);
    try { setReport(await api.uninstallWingetPackage(id)); setPackageId(""); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  const exportBackup = async () => {
    if (!window.confirm("Criar um manifesto winget com os IDs e versões reconhecidos dos aplicativos instalados? O arquivo não contém instaladores, documentos ou chaves de licença.")) return;
    setBusy(true); setError(null); setBackup("");
    try { setBackup(await api.exportReinstallManifest()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };
  return <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
    <section className="card">
      <h2 className="card-title"><PackageCheck size={18} color="#38bdf8" /> Atualizações de aplicativos</h2>
      <p className="card-sub">Consulta o catálogo winget e atualiza apenas o ID informado. A listagem não instala nada.</p>
      <button className="btn" disabled={busy} onClick={() => void scan()}><RefreshCw size={14} /> {busy ? "Consultando..." : "Verificar atualizações"}</button>
      <button className="btn" disabled={busy} onClick={() => void loadInstalled()} style={{ marginLeft: 8 }}>Listar aplicativos instalados</button>
      <button className="btn" disabled={busy} onClick={() => void exportBackup()} style={{ marginLeft: 8 }}><Download size={14} /> Backup para reinstalação</button>
      {backup && <p className="card-sub" role="status">{backup}</p>}
      <div style={{ display: "flex", gap: 8, marginTop: 14, flexWrap: "wrap" }}>
        <input aria-label="ID exato do pacote winget" value={packageId} onChange={(e) => setPackageId(e.target.value)} placeholder="ID exato, por exemplo Publisher.App" style={{ flex: 1, minWidth: 260 }} />
        <button className="btn btn-primary" disabled={busy || !packageId.trim()} onClick={() => void upgrade()}><Upload size={14} /> Atualizar pacote informado</button>
        <button className="btn" disabled={busy || !packageId.trim()} onClick={() => void install()}>Instalar ID</button>
        <button className="btn" disabled={busy || !packageId.trim()} onClick={() => void uninstall()}>Desinstalar ID</button>
      </div>
      {error && <p role="alert" className="card-sub" style={{ color: "#f87171" }}>{error}</p>}
      {report && <pre style={{ whiteSpace: "pre-wrap", overflowX: "auto", maxHeight: 420, padding: 12, background: "#080b10", borderRadius: 8, color: "var(--text-muted)" }}>{report}</pre>}
      {installed && <><h3>Pacotes instalados</h3><pre style={{ whiteSpace: "pre-wrap", overflowX: "auto", maxHeight: 420, padding: 12, background: "#080b10", borderRadius: 8, color: "var(--text-muted)" }}>{installed}</pre></>}
    </section>
  </div>;
}
