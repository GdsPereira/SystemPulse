import { AlertCircle, CheckCircle2, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api, formatBytes } from "../lib/tauri";
import type { CleanPreview, CleanReport } from "../types";

interface CleanerPageProps {
  isElevated: boolean;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export function CleanerPage({ isElevated }: CleanerPageProps) {
  const confirm = useConfirm();
  const toast = useToast();
  const [preview, setPreview] = useState<CleanPreview | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [scanning, setScanning] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [report, setReport] = useState<CleanReport | null>(null);

  const isElevatedRef = useRef(isElevated);
  isElevatedRef.current = isElevated;
  const prevElevatedRef = useRef(isElevated);

  const scan = useCallback(async () => {
    setScanning(true);
    try {
      const res = await api.scanCleaner();
      setPreview(res);
      setSelected(
        res.categories
          .filter((c) => c.selected_by_default && (!c.requires_admin || isElevatedRef.current))
          .map((c) => c.id),
      );
    } catch (err) {
      toast.error(`Falha ao analisar itens de limpeza: ${errorMessage(err)}`);
    } finally {
      setScanning(false);
    }
  }, [toast]);

  useEffect(() => {
    void scan();
  }, [scan]);

  useEffect(() => {
    if (prevElevatedRef.current === isElevated) return;
    prevElevatedRef.current = isElevated;
    if (!preview) return;
    setSelected((prev) => {
      if (isElevated) {
        const toAdd = preview.categories
          .filter((c) => c.selected_by_default && c.requires_admin && !prev.includes(c.id))
          .map((c) => c.id);
        return toAdd.length > 0 ? [...prev, ...toAdd] : prev;
      }
      const adminIds = new Set(preview.categories.filter((c) => c.requires_admin).map((c) => c.id));
      return prev.filter((id) => !adminIds.has(id));
    });
  }, [isElevated, preview]);

  const selectedBytes =
    preview?.categories
      .filter((c) => selected.includes(c.id))
      .reduce((acc, c) => acc + c.bytes, 0) ?? 0;

  const handleClean = async () => {
    if (selected.length === 0 || cleaning) return;
    const accepted = await confirm({
      title: "Confirmar limpeza selecionada",
      description: `Remover ${selected.length} categoria(s) selecionada(s) (${formatBytes(selectedBytes)})? A remoção de arquivos temporários não pode ser desfeita pelo aplicativo.`,
      confirmLabel: "Limpar agora",
      cancelLabel: "Cancelar",
      variant: "destructive",
    });
    if (!accepted) return;

    setCleaning(true);
    try {
      const rep = await api.executeCleaner(selected);
      setReport(rep);
      toast.success(
        `Limpeza concluída: ${formatBytes(rep.bytes_freed)} liberados (${rep.files_deleted} arquivos).`,
      );
      await scan();
    } catch (err) {
      toast.error(`Falha ao executar limpeza: ${errorMessage(err)}`);
    } finally {
      setCleaning(false);
    }
  };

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
            <Trash2 size={18} color="#10b981" /> Limpeza Profunda & Registro Seguro
          </h2>
          <p className="card-sub">
            Pré-visualização obrigatória (dry-run). Cookies, senhas e favoritos de navegadores nunca
            são tocados.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={scan} disabled={scanning || cleaning}>
            <RefreshCw size={14} /> {scanning ? "Analisando..." : "Re-escanear"}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={handleClean}
            disabled={cleaning || scanning || selected.length === 0}
          >
            <Trash2 size={14} />
            {cleaning ? "Limpando..." : `Limpar Selecionados (${formatBytes(selectedBytes)})`}
          </button>
        </div>
      </div>

      {report && (
        <div className="toast-banner">
          <span>
            <CheckCircle2 size={15} style={{ verticalAlign: "middle", marginRight: 6 }} />
            Limpeza concluída: <b>{formatBytes(report.bytes_freed)}</b> liberados (
            {report.files_deleted} arquivos), <b>{report.registry_removed}</b> chaves órfãs
            removidas
            {report.reg_backup_id ? ` (Backup .reg: ${report.reg_backup_id})` : ""}.
            {report.files_skipped_locked > 0 && ` ${report.files_skipped_locked} em uso ignorados.`}
          </span>
        </div>
      )}

      {preview && (
        <div className="card">
          <table className="data-table">
            <thead>
              <tr>
                <th>Usar</th>
                <th>Categoria</th>
                <th>Risco / Escopo</th>
                <th>Itens</th>
                <th>Espaço Recuperável</th>
              </tr>
            </thead>
            <tbody>
              {preview.categories.map((cat) => {
                const checked = selected.includes(cat.id);
                const blockedByAdmin = cat.requires_admin && !isElevated;
                return (
                  <tr key={cat.id}>
                    <td>
                      <input
                        type="checkbox"
                        aria-label={`Selecionar ${cat.name}`}
                        checked={checked}
                        disabled={blockedByAdmin}
                        onChange={(e) =>
                          setSelected((prev) =>
                            e.target.checked
                              ? [...prev, cat.id]
                              : prev.filter((id) => id !== cat.id),
                          )
                        }
                      />
                    </td>
                    <td>
                      <div style={{ fontWeight: 600 }}>{cat.name}</div>
                      <div className="card-sub">{cat.description}</div>
                    </td>
                    <td>
                      {cat.risk_level === "safe" && <span className="pill green">Seguro</span>}
                      {cat.risk_level === "browser" && (
                        <span className={`pill ${cat.browser_running ? "amber" : "sky"}`}>
                          {cat.browser_running ? "Navegador Aberto" : "Navegador (Cache)"}
                        </span>
                      )}
                      {cat.risk_level === "optional_shader" && (
                        <span className="pill amber">Opcional (Shaders)</span>
                      )}
                      {cat.risk_level === "registry_safe" && (
                        <span className="pill sky">
                          <ShieldCheck size={12} /> Registro + .reg
                        </span>
                      )}
                      {blockedByAdmin && (
                        <span className="pill red" style={{ marginLeft: 6 }}>
                          Admin
                        </span>
                      )}
                    </td>
                    <td>{cat.item_count.toLocaleString()}</td>
                    <td style={{ fontWeight: 700 }}>{formatBytes(cat.bytes)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {preview && preview.registry_findings.length > 0 && (
        <div className="card">
          <div className="card-title" style={{ marginBottom: 8 }}>
            <AlertCircle size={15} color="#38bdf8" /> Amostra de Entradas Órfãs de Registro (
            {preview.registry_findings.length})
          </div>
          <div style={{ maxHeight: 220, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Regra</th>
                  <th>Chave</th>
                  <th>Alvo Inexistente</th>
                </tr>
              </thead>
              <tbody>
                {preview.registry_findings.slice(0, 30).map((f) => (
                  <tr key={f.id}>
                    <td>
                      <span className="pill muted">{f.rule}</span>
                    </td>
                    <td className="card-sub">
                      {f.hive}\{f.subkey}
                    </td>
                    <td className="card-sub">{f.target_path}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
