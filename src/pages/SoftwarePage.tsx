import { Download, PackageCheck, RefreshCw, Upload } from "lucide-react";
import { useMemo, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api } from "../lib/tauri";

interface WingetRow {
  name: string;
  id: string;
  version: string;
  available?: string;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function parseWingetTable(raw: string): WingetRow[] | null {
  if (!raw.trim()) return null;
  const lines = raw.replace(/\r/g, "").split("\n");
  const sepIndex = lines.findIndex((line) => /^-{10,}$/.test(line.trim()));
  if (sepIndex <= 0) return null;

  const headerLine = lines[sepIndex - 1];
  if (!headerLine) return null;
  const headers = headerLine
    .trim()
    .split(/\s{2,}/)
    .map((h) => h.trim().toLowerCase());
  const idIdx = headers.indexOf("id");
  if (idIdx < 0) return null;

  const rows: WingetRow[] = [];
  for (let i = sepIndex + 1; i < lines.length; i += 1) {
    const line = lines[i]?.trim() ?? "";
    if (!line) continue;
    if (/^\d+\s+(upgrade|upgrades|atualiza)/i.test(line)) break;

    const cols = line.split(/\s{2,}/).map((c) => c.trim());
    if (cols.length <= idIdx) continue;
    const id = cols[idIdx];
    if (!id || /\s/.test(id) || id.length < 2) continue;

    rows.push({
      name: cols[0] || id,
      id,
      version: cols[idIdx + 1] ?? "",
      available: cols[idIdx + 2],
    });
  }

  return rows.length > 0 ? rows : null;
}

export function SoftwarePage() {
  const confirm = useConfirm();
  const toast = useToast();
  const [report, setReport] = useState("");
  const [packageId, setPackageId] = useState("");
  const [installed, setInstalled] = useState("");
  const [backup, setBackup] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const upgradeRows = useMemo(() => parseWingetTable(report), [report]);
  const installedRows = useMemo(() => parseWingetTable(installed), [installed]);

  const scan = async () => {
    setBusy(true);
    setError(null);
    try {
      setReport(await api.listWingetUpgrades());
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao consultar atualizações winget: ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const upgrade = async (targetId?: string) => {
    const id = (targetId ?? packageId).trim();
    if (!id) return;
    const accepted = await confirm({
      title: "Atualizar pacote via winget",
      description: `Confirma atualizar somente o pacote "${id}" pelo winget?`,
      confirmLabel: "Atualizar",
      cancelLabel: "Cancelar",
    });
    if (!accepted) return;

    setBusy(true);
    setError(null);
    try {
      const result = await api.upgradeWingetPackage(id);
      setReport(result);
      setPackageId("");
      toast.success(`Pacote "${id}" atualizado.`);
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao atualizar "${id}": ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const loadInstalled = async () => {
    setBusy(true);
    setError(null);
    try {
      setInstalled(await api.listWingetPackages());
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao listar aplicativos instalados: ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const install = async () => {
    const id = packageId.trim();
    if (!id) return;
    const accepted = await confirm({
      title: "Instalar pacote via winget",
      description: `Confirma instalar o pacote "${id}" pelo winget?`,
      confirmLabel: "Instalar",
      cancelLabel: "Cancelar",
    });
    if (!accepted) return;

    setBusy(true);
    setError(null);
    try {
      const result = await api.installWingetPackage(id);
      setReport(result);
      setPackageId("");
      toast.success(`Pacote "${id}" instalado.`);
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao instalar "${id}": ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const uninstall = async (targetId?: string) => {
    const id = (targetId ?? packageId).trim();
    if (!id) return;
    const accepted = await confirm({
      title: "Desinstalar pacote via winget",
      description: `Confirma desinstalar o pacote "${id}"? Esta ação remove o aplicativo.`,
      confirmLabel: "Desinstalar",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setBusy(true);
    setError(null);
    try {
      const result = await api.uninstallWingetPackage(id);
      setReport(result);
      setPackageId("");
      toast.success(`Pacote "${id}" desinstalado.`);
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao desinstalar "${id}": ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const exportBackup = async () => {
    const accepted = await confirm({
      title: "Exportar manifesto winget",
      description:
        "Criar um manifesto winget com os IDs e versões reconhecidos dos aplicativos instalados? O arquivo não contém instaladores, documentos ou chaves de licença.",
      confirmLabel: "Exportar",
      cancelLabel: "Cancelar",
    });
    if (!accepted) return;

    setBusy(true);
    setError(null);
    setBackup("");
    try {
      const result = await api.exportReinstallManifest();
      setBackup(result);
      toast.success("Manifesto de reinstalação exportado.");
    } catch (e) {
      const msg = errorMessage(e);
      setError(msg);
      toast.error(`Falha ao exportar manifesto: ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <h2 className="card-title">
          <PackageCheck size={18} color="#38bdf8" /> Atualizações de aplicativos
        </h2>
        <p className="card-sub">
          Consulta o catálogo winget e atualiza apenas o ID informado. A listagem não instala nada.
        </p>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button type="button" className="btn" disabled={busy} onClick={() => void scan()}>
            <RefreshCw size={14} /> {busy ? "Consultando..." : "Verificar atualizações"}
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() => void loadInstalled()}
          >
            Listar aplicativos instalados
          </button>
          <button type="button" className="btn" disabled={busy} onClick={() => void exportBackup()}>
            <Download size={14} /> Backup para reinstalação
          </button>
        </div>
        {backup && (
          <p className="card-sub" role="status">
            {backup}
          </p>
        )}
        <div style={{ display: "flex", gap: 8, marginTop: 14, flexWrap: "wrap" }}>
          <input
            className="input"
            aria-label="ID exato do pacote winget"
            value={packageId}
            onChange={(e) => setPackageId(e.target.value)}
            placeholder="ID exato, por exemplo Publisher.App"
            style={{ flex: 1, minWidth: 260 }}
          />
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy || !packageId.trim()}
            onClick={() => void upgrade()}
          >
            <Upload size={14} /> Atualizar pacote informado
          </button>
          <button
            type="button"
            className="btn"
            disabled={busy || !packageId.trim()}
            onClick={() => void install()}
          >
            Instalar ID
          </button>
          <button
            type="button"
            className="btn btn-danger"
            disabled={busy || !packageId.trim()}
            onClick={() => void uninstall()}
          >
            Desinstalar ID
          </button>
        </div>
        {error && (
          <p role="alert" className="card-sub" style={{ color: "#f87171" }}>
            {error}
          </p>
        )}

        {report &&
          (upgradeRows ? (
            <div style={{ marginTop: 14, maxHeight: 420, overflowY: "auto" }}>
              <table className="data-table">
                <thead>
                  <tr>
                    <th>Aplicativo</th>
                    <th>ID</th>
                    <th>Versão</th>
                    <th>Disponível</th>
                    <th>Ações</th>
                  </tr>
                </thead>
                <tbody>
                  {upgradeRows.map((row, idx) => (
                    <tr key={`${row.id}-${idx}`}>
                      <td style={{ fontWeight: 600 }}>{row.name}</td>
                      <td className="card-sub">{row.id}</td>
                      <td className="card-sub">{row.version || "-"}</td>
                      <td className="card-sub">{row.available || "-"}</td>
                      <td>
                        <div style={{ display: "flex", gap: 6 }}>
                          <button
                            type="button"
                            className="btn"
                            style={{ padding: "4px 8px" }}
                            disabled={busy}
                            onClick={() => setPackageId(row.id)}
                          >
                            Selecionar
                          </button>
                          <button
                            type="button"
                            className="btn btn-primary"
                            style={{ padding: "4px 8px" }}
                            disabled={busy}
                            onClick={() => void upgrade(row.id)}
                          >
                            Atualizar
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <pre
              style={{
                whiteSpace: "pre-wrap",
                overflowX: "auto",
                maxHeight: 420,
                padding: 12,
                background: "#080b10",
                borderRadius: 8,
                color: "var(--text-muted)",
                marginTop: 14,
              }}
            >
              {report}
            </pre>
          ))}

        {installed && (
          <>
            <h3 style={{ marginTop: 16 }}>Pacotes instalados</h3>
            {installedRows ? (
              <div style={{ maxHeight: 420, overflowY: "auto" }}>
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Aplicativo</th>
                      <th>ID</th>
                      <th>Versão</th>
                      <th>Ações</th>
                    </tr>
                  </thead>
                  <tbody>
                    {installedRows.map((row, idx) => (
                      <tr key={`${row.id}-${idx}`}>
                        <td style={{ fontWeight: 600 }}>{row.name}</td>
                        <td className="card-sub">{row.id}</td>
                        <td className="card-sub">{row.version || "-"}</td>
                        <td>
                          <div style={{ display: "flex", gap: 6 }}>
                            <button
                              type="button"
                              className="btn"
                              style={{ padding: "4px 8px" }}
                              disabled={busy}
                              onClick={() => setPackageId(row.id)}
                            >
                              Selecionar
                            </button>
                            <button
                              type="button"
                              className="btn btn-danger"
                              style={{ padding: "4px 8px" }}
                              disabled={busy}
                              onClick={() => void uninstall(row.id)}
                            >
                              Desinstalar
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <pre
                style={{
                  whiteSpace: "pre-wrap",
                  overflowX: "auto",
                  maxHeight: 420,
                  padding: 12,
                  background: "#080b10",
                  borderRadius: 8,
                  color: "var(--text-muted)",
                }}
              >
                {installed}
              </pre>
            )}
          </>
        )}
      </section>
    </div>
  );
}
