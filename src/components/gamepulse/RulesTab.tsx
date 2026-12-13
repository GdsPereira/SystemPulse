import { Shield } from "lucide-react";
import type { AppConfig } from "../../types";

interface RulesTabProps {
  config: AppConfig;
  newWhitelist: string;
  newGame: string;
  busyKey: string | null;
  onWhitelistChange: (value: string) => void;
  onNewGameChange: (value: string) => void;
  onAddWhitelist: () => void;
  onRemoveWhitelist: (exe: string) => void;
  onAddCustomGame: () => void;
  onRemoveCustomGame: (exe: string) => void;
  onToggleStartup: (enabled: boolean) => void;
}

export function RulesTab({
  config,
  newWhitelist,
  newGame,
  busyKey,
  onWhitelistChange,
  onNewGameChange,
  onAddWhitelist,
  onRemoveWhitelist,
  onAddCustomGame,
  onRemoveCustomGame,
  onToggleStartup,
}: RulesTabProps) {
  return (
    <div className="grid-2" role="tabpanel" aria-label="Regras e Whitelist">
      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <div className="card-title">
          <Shield size={15} color="#10b981" /> Whitelist (Nunca Conter)
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            className="input"
            style={{ flex: 1 }}
            aria-label="Adicionar executável na whitelist"
            placeholder="ex: spotify.exe"
            value={newWhitelist}
            onChange={(e) => onWhitelistChange(e.target.value)}
          />
          <button
            type="button"
            className="btn btn-primary"
            disabled={busyKey === "whitelist-add" || !newWhitelist.trim()}
            onClick={onAddWhitelist}
          >
            Adicionar
          </button>
        </div>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
          {config.user_whitelist.map((w) => (
            <button
              type="button"
              key={w}
              className="pill green"
              style={{ cursor: "pointer" }}
              disabled={busyKey === `whitelist-remove:${w}`}
              onClick={() => onRemoveWhitelist(w)}
              title="Clique para remover"
              aria-label={`Remover ${w} da whitelist`}
            >
              {w} ×
            </button>
          ))}
        </div>
      </div>

      <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <div className="card-title">Jogos Manuais & Autostart</div>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            className="input"
            style={{ flex: 1 }}
            aria-label="Adicionar jogo manual"
            placeholder="ex: meujogo.exe"
            value={newGame}
            onChange={(e) => onNewGameChange(e.target.value)}
          />
          <button
            type="button"
            className="btn btn-cyan"
            disabled={busyKey === "game-add" || !newGame.trim()}
            onClick={onAddCustomGame}
          >
            Adicionar Jogo
          </button>
        </div>
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
          {config.custom_games.map((g) => (
            <button
              type="button"
              key={g}
              className="pill sky"
              style={{ cursor: "pointer" }}
              disabled={busyKey === `game-remove:${g}`}
              onClick={() => onRemoveCustomGame(g)}
              aria-label={`Remover jogo ${g}`}
            >
              {g} ×
            </button>
          ))}
        </div>
        <label
          style={{ display: "flex", alignItems: "center", gap: 8, marginTop: 6, cursor: "pointer" }}
        >
          <input
            type="checkbox"
            checked={config.run_at_startup}
            disabled={busyKey === "startup-toggle"}
            onChange={(e) => onToggleStartup(e.target.checked)}
          />
          Iniciar SystemPulse minimizado na bandeja com o Windows
        </label>
      </div>
    </div>
  );
}
