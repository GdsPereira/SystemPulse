import { Download, RefreshCw, RotateCw } from "lucide-react";
import { useState } from "react";
import { useConfirm } from "../components/ConfirmDialog";
import { useToast } from "../components/ToastProvider";
import { api, formatBytes } from "../lib/tauri";
import type { WindowsUpdateItem } from "../types";

interface UpdatesPageProps {
  isElevated: boolean;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export function UpdatesPage({ isElevated }: UpdatesPageProps) {
  const confirm = useConfirm();
  const toast = useToast();
  const [items, setItems] = useState<WindowsUpdateItem[]>([]);
  const [scanned, setScanned] = useState(false);
  const [busy, setBusy] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const search = async () => {
    setBusy(true);
    setMessage(null);
    try {
      setItems(await api.searchWindowsUpdates());
      setScanned(true);
    } catch (error) {
      const msg = errorMessage(error);
      setMessage(msg);
      toast.error(`Falha ao buscar atualizações: ${msg}`);
    } finally {
      setBusy(false);
    }
  };

  const install = async (item: WindowsUpdateItem) => {
    if (!isElevated || busy || busyId !== null) return;
    const size = item.size_bytes ? ` Tamanho estimado: ${formatBytes(item.size_bytes)}.` : "";
    const accepted = await confirm({
      title: "Instalar atualização do Windows",
      description: `${item.title}.${size} A atualização vem do Windows Update e pode exigir reinicialização.`,
      confirmLabel: "Instalar",
      cancelLabel: "Cancelar",
    });
    if (!accepted) return;

    setBusy(true);
    setBusyId(item.update_id);
    setMessage(null);
    try {
      const result = await api.installWindowsUpdate(item.update_id);
      const outcome =
        result.result_code === 3 ? " Concluída com avisos do Windows." : " Instalada com sucesso.";
      const fullMsg =
        result.message + outcome + (result.reboot_required ? " Reinicialização necessária." : "");
      setMessage(fullMsg);
      toast.success(fullMsg);
      await search();
    } catch (error) {
      const msg = errorMessage(error);
      setMessage(msg);
      toast.error(`Falha ao instalar atualização: ${msg}`);
    } finally {
      setBusy(false);
      setBusyId(null);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <section className="card">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: 12,
          }}
        >
          <div>
            <h2 className="card-title">
              <RotateCw size={18} color="#38bdf8" /> Atualizações do Windows
            </h2>
            <p className="card-sub">
              Busca e instalação usam o Windows Update Agent oficial. Instalação individual exige
              confirmação.
            </p>
          </div>
          <button type="button" className="btn" disabled={busy} onClick={() => void search()}>
            <RefreshCw size={14} />{" "}
            {busy && busyId === null ? "Consultando..." : "Verificar atualizações"}
          </button>
        </div>
        {!isElevated && (
          <p className="card-sub" style={{ marginTop: 8 }}>
            Modo Administrador necessário para instalar atualizações diretamente pelo Windows Update
            Agent.
          </p>
        )}
        {message && (
          <p className="card-sub" role="status">
            {message}
          </p>
        )}
        {scanned && items.length === 0 && (
          <p className="card-sub">
            Nenhuma atualização aplicável foi encontrada pelo Windows Update.
          </p>
        )}
        {items.map((item) => (
          <div
            key={item.update_id}
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
              padding: 12,
              borderTop: "1px solid var(--border)",
            }}
          >
            <div>
              <b>{item.title}</b>
              <div className="card-sub">
                {item.kb_ids.length ? `${item.kb_ids.map((id) => `KB${id}`).join(", ")} • ` : ""}
                {formatBytes(item.size_bytes)}
                {item.mandatory ? " • Obrigatória" : ""}
                {item.downloaded ? " • Baixada" : ""}
              </div>
            </div>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy || !isElevated}
              title={!isElevated ? "Requer Modo Administrador" : ""}
              onClick={() => void install(item)}
            >
              <Download size={14} />{" "}
              {!isElevated ? "Admin" : busyId === item.update_id ? "Instalando..." : "Instalar"}
            </button>
          </div>
        ))}
      </section>
    </div>
  );
}
