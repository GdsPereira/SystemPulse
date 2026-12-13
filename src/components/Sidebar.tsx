import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Cpu,
  Download,
  Gauge,
  HardDrive,
  LifeBuoy,
  PackageCheck,
  Power,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  Wrench,
  Zap,
} from "lucide-react";
import { useState } from "react";
import type { NavPage, TurboProfile } from "../types";

interface SidebarProps {
  activePage: NavPage;
  onSelect: (page: NavPage) => void;
  isElevated: boolean;
  onElevate: () => void;
  turboProfile: TurboProfile;
  gameActive: boolean;
}

const NAV_GROUPS: {
  label: string;
  items: { id: NavPage; label: string; icon: typeof Activity }[];
}[] = [
  { label: "Visão geral", items: [{ id: "care", label: "Visão geral", icon: Gauge }] },
  {
    label: "Sistema",
    items: [
      { id: "drivers", label: "Drivers", icon: Cpu },
      { id: "tuner", label: "Inicialização", icon: Power },
      { id: "cleaner", label: "Limpeza", icon: Trash2 },
      { id: "security", label: "Segurança", icon: Shield },
      { id: "diagnostics", label: "Diagnóstico", icon: Activity },
      { id: "updates", label: "Windows Update", icon: Download },
    ],
  },
  {
    label: "Ferramentas",
    items: [
      { id: "software", label: "Aplicativos", icon: PackageCheck },
      { id: "toolbox", label: "Caixa de ferramentas", icon: Wrench },
    ],
  },
  {
    label: "GamePulse",
    items: [
      { id: "gameboost", label: "Turbo", icon: Zap },
      { id: "rescue", label: "Centro de Resgate", icon: LifeBuoy },
    ],
  },
];

export function Sidebar({
  activePage,
  onSelect,
  isElevated,
  onElevate,
  turboProfile,
  gameActive,
}: SidebarProps) {
  const [collapsed, setCollapsed] = useState(false);

  return (
    <aside className={`sidebar ${collapsed ? "sidebar-collapsed" : ""}`}>
      <div className="brand-box">
        <div className="brand-icon">
          <Activity size={19} strokeWidth={2.2} />
        </div>
        {!collapsed && (
          <div className="brand-copy">
            <div className="brand-title">SystemPulse</div>
            <div className="brand-sub">Manutenção do sistema</div>
          </div>
        )}
      </div>

      <button
        type="button"
        className="sidebar-collapse"
        onClick={() => setCollapsed((value) => !value)}
        aria-label={collapsed ? "Expandir navegação" : "Recolher navegação"}
        aria-expanded={!collapsed}
        title={collapsed ? "Expandir navegação" : "Recolher navegação"}
      >
        {collapsed ? <ChevronRight size={15} /> : <ChevronLeft size={15} />}
      </button>

      <nav className="nav-list" aria-label="Navegação principal">
        {NAV_GROUPS.map((group) => (
          <section className="nav-group" key={group.label}>
            {!collapsed && <div className="nav-group-label">{group.label}</div>}
            {group.items.map((item) => {
              const Icon = item.icon;
              const active = activePage === item.id;
              const badge =
                item.id === "gameboost"
                  ? gameActive
                    ? "ON"
                    : turboProfile === "work_focus"
                      ? "FOCO"
                      : null
                  : null;
              return (
                <button
                  type="button"
                  key={item.id}
                  className={`nav-item ${active ? "active" : ""}`}
                  onClick={() => onSelect(item.id)}
                  aria-current={active ? "page" : undefined}
                  title={collapsed ? item.label : undefined}
                >
                  <Icon size={17} strokeWidth={1.8} />
                  {!collapsed && <span className="nav-label">{item.label}</span>}
                  {!collapsed && badge && (
                    <span className={`nav-badge ${gameActive ? "nav-badge-live" : ""}`}>
                      {badge}
                    </span>
                  )}
                </button>
              );
            })}
          </section>
        ))}
      </nav>

      <div className="sidebar-footer">
        {isElevated ? (
          <div className="admin-status" title="Modo Administrador ativo">
            <ShieldCheck size={16} />
            {!collapsed && <span>Modo Administrador</span>}
          </div>
        ) : (
          <button
            type="button"
            className="btn btn-admin"
            onClick={onElevate}
            title="Reinicia elevado para liberar ações administrativas"
          >
            <ShieldAlert size={15} />
            {!collapsed && <span>Elevar para Admin</span>}
          </button>
        )}
        {!collapsed && (
          <div className="sidebar-hint">
            <HardDrive size={12} /> Fechar no X mantém o app na bandeja
          </div>
        )}
      </div>
    </aside>
  );
}
