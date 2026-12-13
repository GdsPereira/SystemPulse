import { AlertTriangle, Archive } from "lucide-react";
import type { PnpDeviceInfo } from "../../types";

interface DevicesTabProps {
  devices: PnpDeviceInfo[];
  totalDevices: number;
  query: string;
  exportingDeviceId: string | null;
  onQueryChange: (value: string) => void;
  onExportDevice: (device: PnpDeviceInfo) => void;
}

export function DevicesTab({
  devices,
  totalDevices,
  query,
  exportingDeviceId,
  onQueryChange,
  onExportDevice,
}: DevicesTabProps) {
  return (
    <div
      className="card"
      role="tabpanel"
      aria-label="Dispositivos PnP"
      style={{ display: "flex", flexDirection: "column", gap: 12 }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 10,
        }}
      >
        <input
          className="input"
          style={{ width: 320 }}
          aria-label="Filtrar dispositivos PnP"
          placeholder="Filtrar por dispositivo, classe, fabricante ou .inf..."
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
        />
        <span className="card-sub">
          Mostrando {devices.length} de {totalDevices} dispositivos PnP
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
            {devices.map((device) => (
              <tr key={device.id}>
                <td>
                  {device.status === "problem" ? (
                    <span className="pill red">
                      <AlertTriangle size={12} /> Erro {device.problem_code}
                    </span>
                  ) : device.status === "generic_inbox" ? (
                    <span className="pill amber">Genérico</span>
                  ) : (
                    <span className="pill green">OK</span>
                  )}
                </td>
                <td>
                  <div style={{ fontWeight: 600 }}>{device.name}</div>
                  <div className="card-sub">{device.provider_name || device.manufacturer}</div>
                </td>
                <td>{device.class_name}</td>
                <td className="card-sub">
                  {device.driver_version || "-"} <br /> {device.driver_date || ""}
                </td>
                <td>
                  <span className={`pill ${device.is_oem_inf ? "sky" : "muted"}`}>
                    {device.inf_name || "-"}
                  </span>
                </td>
                <td>
                  {device.is_oem_inf ? (
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "4px 8px", fontSize: 11.5 }}
                      disabled={exportingDeviceId === device.id}
                      onClick={() => onExportDevice(device)}
                    >
                      <Archive size={12} />{" "}
                      {exportingDeviceId === device.id ? "Exportando..." : "Exportar .INF"}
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
  );
}
