import { CheckCircle2, Download } from "lucide-react";
import { formatBytes } from "../../lib/tauri";
import type { WuaSearchOutcome } from "../../types";

interface UpdatesTabProps {
  wua: WuaSearchOutcome;
  isElevated: boolean;
  searchingWua: boolean;
  installing: boolean;
  selectedUpdateIds: string[];
  onToggleSelect: (updateId: string, checked: boolean) => void;
  onSearchWua: () => void;
  onInstallSelected: () => void;
}

export function UpdatesTab({
  wua,
  isElevated,
  searchingWua,
  installing,
  selectedUpdateIds,
  onToggleSelect,
  onSearchWua,
  onInstallSelected,
}: UpdatesTabProps) {
  return (
    <div className="card" role="tabpanel" aria-label="Atualizações do Windows Update">
      {wua.status === "unavailable" ? (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
          }}
        >
          <span className="card-sub">{wua.reason}</span>
          <button
            type="button"
            className="btn btn-cyan"
            onClick={onSearchWua}
            disabled={searchingWua}
          >
            Consultar Agora
          </button>
        </div>
      ) : wua.updates.length === 0 ? (
        <div className="pill green">
          <CheckCircle2 size={14} /> Nenhuma oferta de driver pendente foi encontrada no Windows
          Update.
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span className="card-sub">
              Fonte: Windows Update. O SystemPulse cria Ponto de Restauração e exporta o `.inf`
              atual quando disponível. Ofertas sem vínculo por ID não podem ser selecionadas. O WUA
              não fornece o número da versão candidata nesta consulta; exibimos o título e a data
              sem afirmar que a versão é numericamente mais nova.
            </span>
            <button
              type="button"
              className="btn btn-primary"
              disabled={!isElevated || installing || selectedUpdateIds.length === 0}
              onClick={onInstallSelected}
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
              {wua.updates.map((u) => {
                const checked = selectedUpdateIds.includes(u.update_id);
                const isMatched = u.match_kind !== "unmatched" && Boolean(u.matched_device_name);
                return (
                  <tr key={u.update_id}>
                    <td>
                      <input
                        type="checkbox"
                        aria-label={`Selecionar ${u.title}`}
                        checked={checked}
                        disabled={!isMatched || installing}
                        onChange={(e) => onToggleSelect(u.update_id, e.target.checked)}
                      />
                    </td>
                    <td style={{ fontWeight: 600 }}>{u.title}</td>
                    <td>
                      {u.matched_device_name ?? u.driver_model}
                      <div className="card-sub">
                        {u.match_kind === "hardware_id"
                          ? "Hardware ID compatível"
                          : u.match_kind === "compatible_id"
                            ? "Compatible ID compatível"
                            : "Sem correspondência local — bloqueado"}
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
  );
}
