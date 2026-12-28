import { NavLink, Outlet, useLocation } from "react-router-dom";
import {
  Activity,
  Boxes,
  Cpu,
  Gauge,
  Languages,
  LayoutDashboard,
  Lightbulb,
  Mic,
  Settings,
  Ship,
  SlidersHorizontal,
  Workflow,
} from "lucide-react";
import { useT } from "@/i18n/useT";
import { useApp } from "@/store/useApp";
import { Badge } from "@/components/ui/badge";
import { SimPanel } from "./SimPanel";
import { useEffect } from "react";

const links = [
  { to: "/", key: "overview", icon: LayoutDashboard },
  { to: "/workflows", key: "workflows", icon: Workflow },
  { to: "/cockpit", key: "cockpit", icon: Gauge },
  { to: "/lighting", key: "lighting", icon: Lightbulb },
  { to: "/voice", key: "voice", icon: Mic },
  { to: "/input", key: "input", icon: SlidersHorizontal },
  { to: "/telemetry", key: "telemetry", icon: Activity },
  { to: "/profiles", key: "profiles", icon: Boxes },
  { to: "/devices", key: "devices", icon: Cpu },
  { to: "/settings", key: "settings", icon: Settings },
] as const;

export function Shell() {
  const t = useT();
  const bootstrap = useApp((s) => s.bootstrap);
  const telemetry = useApp((s) => s.telemetry);
  const notices = useApp((s) => s.notices);
  const locale = useApp((s) => s.locale);
  const setLocale = useApp((s) => s.setLocale);
  const error = useApp((s) => s.error);
  const loc = useLocation();

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  const hideSim = loc.pathname.startsWith("/dashboard");

  return (
    <div className="min-h-screen grid grid-cols-[240px_1fr] bg-[radial-gradient(circle_at_top,_#122038,_#070b12_55%)]">
      <aside className="border-r border-cyan-400/10 bg-night-950/80 p-4 flex flex-col gap-6 h-screen sticky top-0 overflow-y-auto">
        <div className="flex items-center gap-3">
          <Ship className="text-cyan-300" />
          <div>
            <div className="font-display text-2xl leading-none tracking-widest text-cyan-100">STARCORE</div>
            <div className="text-[10px] uppercase tracking-[0.25em] text-white/40">{t.tagline}</div>
          </div>
        </div>
        <nav className="flex flex-col gap-1">
          {links.map((l) => (
            <NavLink
              key={l.to}
              to={l.to}
              end={l.to === "/"}
              className={({ isActive }) =>
                `flex items-center gap-2 rounded-md px-3 py-2 text-sm ${
                  isActive ? "bg-cyan-400/15 text-cyan-100" : "text-white/60 hover:bg-white/5"
                }`
              }
            >
              <l.icon size={16} />
              {t.nav[l.key]}
            </NavLink>
          ))}
        </nav>
        <div className="mt-auto space-y-2">
          <div className="flex gap-2 flex-wrap">
            <Badge tone={telemetry?.meta.connected ? "green" : "red"}>
              {telemetry?.meta.connected ? t.connected : t.disconnected}
            </Badge>
            {telemetry?.meta.simulated && <Badge tone="orange">{t.simulated}</Badge>}
            {telemetry && !telemetry.meta.simulated && <Badge tone="cyan">{t.live}</Badge>}
            {telemetry?.meta.stale && <Badge tone="red">{t.stale}</Badge>}
          </div>
          <button
            className="flex items-center gap-2 text-xs text-white/50 hover:text-cyan-200"
            onClick={() => setLocale(locale === "en" ? "fr" : "en")}
          >
            <Languages size={14} /> {locale.toUpperCase()}
          </button>
        </div>
      </aside>
      <div className="grid grid-rows-[auto_1fr] min-h-screen">
        <header className="flex items-center justify-between px-6 py-3 border-b border-cyan-400/10">
          <div className="hud-label">{telemetry?.vehicle?.state.name ?? "—"}</div>
          <div className="flex gap-2 flex-wrap justify-end">
            {notices
              .filter((n) => Date.now() - n.ts < 20_000)
              .slice(0, 2)
              .map((n) => (
                <button
                  key={n.id}
                  onClick={() =>
                    useApp.setState({ notices: notices.filter((x) => x.id !== n.id) })
                  }
                >
                  <Badge tone={n.level === "critical" ? "red" : "orange"}>{n.title}</Badge>
                </button>
              ))}
          </div>
        </header>
        <div className={`p-6 gap-6 ${hideSim ? "" : "grid grid-cols-[1fr_320px]"}`}>
          <main className="min-w-0">
            {error && (
              <div className="mb-4 rounded-lg border border-red-400/40 bg-red-500/10 p-3 text-sm text-red-200">
                {error} — start the core with <code>cargo run -p starcore-server</code>
              </div>
            )}
            <Outlet />
          </main>
          {!hideSim && <SimPanel />}
        </div>
      </div>
    </div>
  );
}
