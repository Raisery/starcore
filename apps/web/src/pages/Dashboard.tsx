import { useEffect } from "react";
import { WidgetView } from "@/components/Widgets";
import { Badge } from "@/components/ui/badge";
import { useT } from "@/i18n/useT";
import { useApp } from "@/store/useApp";

export function Dashboard() {
  const t = useT();
  const bootstrap = useApp((s) => s.bootstrap);
  const dashboard = useApp((s) => s.dashboard);
  const dashboards = useApp((s) => s.dashboards);
  const setActiveDashboard = useApp((s) => s.setActiveDashboard);
  const telemetry = useApp((s) => s.telemetry);
  const notices = useApp((s) => s.notices);
  const catalog = useApp((s) => s.mfdCatalog);
  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);
  if (!dashboard) return <div className="p-6 text-white/40">Connecting…</div>;

  return (
    <div className="min-h-screen bg-[#05080d] p-4">
      <div className="flex justify-between items-center mb-4 gap-3 flex-wrap">
        <div className="font-display text-2xl tracking-[0.3em] text-cyan-200">STARCORE</div>
        <div className="flex gap-2 items-center flex-wrap">
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-1 text-xs"
            value={dashboard.id}
            onChange={(e) => setActiveDashboard(e.target.value)}
          >
            {dashboards.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
          </select>
          {telemetry?.meta.simulated && <Badge tone="orange">{t.simulated}</Badge>}
          <Badge tone={telemetry?.meta.connected ? "green" : "red"}>
            {telemetry?.meta.connected ? t.connected : t.disconnected}
          </Badge>
        </div>
      </div>
      <div
        className="grid gap-3"
        style={{ gridTemplateColumns: `repeat(${dashboard.cols}, minmax(0, 1fr))` }}
      >
        {dashboard.widgets.map((w) => (
          <div key={w.id} style={{ gridColumn: `span ${Math.min(w.w, dashboard.cols)}`, minHeight: dashboard.rowHeight * w.h }}>
            <WidgetView widget={w} telemetry={telemetry} notices={notices} catalog={catalog} />
          </div>
        ))}
      </div>
    </div>
  );
}
