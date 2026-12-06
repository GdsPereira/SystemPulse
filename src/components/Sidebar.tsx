import {
  Activity,
  Cpu,
  HardDrive,
  LifeBuoy,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wrench,
  Zap,
} from "lucide-react";
import type { NavPage, TurboProfile } from "../types";

interface SidebarProps {
  activePage: NavPage;
  onSelect: (page: NavPage) => void;
  isElevated: boolean;
  onElevate: () => void;
  turboProfile: TurboProfile;
  gameActive: boolean;
}

const NAV_ITEMS: { id: NavPage; label: string; icon: typeof Activity }[] = [
  { id: "care", label: "1-Click Care", icon: Sparkles },
  { id: "drivers", label: "Drivers & Runtimes", icon: Cpu },
  { id: "cleaner", label: "Limpeza Profunda", icon: Trash2 },
  { id: "tuner", label: "Acelerar & Boot", icon: Zap },
  { id: "gameboost", label: "GamePulse Turbo", icon: Activity },
  { id: "toolbox", label: "Ferramentas", icon: Wrench },
  { id: "rescue", label: "Centro de Resgate", icon: LifeBuoy },
];

export function Sidebar({
  activePage,
  onSelect,
  isElevated,
  onElevate,
  turboProfile,
  gameActive,
}: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand-box">
        <div className="brand-icon">
          <HardDrive size={20} />
        </div>
        <div>
          <div className="brand-title">SystemPulse</div>
          <div className="brand-sub">Care • Drivers • GamePulse</div>
        </div>
      </div>

      <nav className="nav-list">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = activePage === item.id;
          return (
            <button
              key={item.id}
              className={`nav-item ${active ? "active" : ""}`}
              onClick={() => onSelect(item.id)}
            >
              <span className="nav-left">
                <Icon size={16} />
                <span>{item.label}</span>
              </span>
              {item.id === "gameboost" && gameActive && (
                <span className="pill green" style={{ padding: "1px 6px", fontSize: 10 }}>
                  ON
                </span>
              )}
              {item.id === "gameboost" && !gameActive && turboProfile === "work_focus" && (
                <span className="pill sky" style={{ padding: "1px 6px", fontSize: 10 }}>
                  FOCO
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div
        style={{
          borderTop: "1px solid var(--border)",
          paddingTop: 12,
          display: "flex",
          flexDirection: "column",
          gap: 8,
        }}
      >
        {isElevated ? (
          <div className="pill green" style={{ justifyContent: "center", padding: "6px 10px" }}>
            <ShieldCheck size={14} />
            Modo Administrador
          </div>
        ) : (
          <button
            className="btn btn-amber"
            style={{ width: "100%" }}
            onClick={onElevate}
            title="Reinicia elevado para liberar instalação de drivers, QoS, SFC/DISM e limpeza de sistema"
          >
            <ShieldAlert size={14} />
            Elevar para Admin
          </button>
        )}
        <div style={{ fontSize: 10.5, color: "var(--text-dim)", textAlign: "center" }}>
          Fechar no [X] mantém na bandeja
        </div>
      </div>
    </aside>
  );
}
