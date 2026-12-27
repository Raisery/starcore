import { useState } from "react";
import { Link } from "react-router-dom";
import { WidgetView } from "@/components/Widgets";
import { Button } from "@/components/ui/button";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import type { DashboardWidget } from "@/lib/types";
import { useApp } from "@/store/useApp";

const TYPES = ["fuel", "quantumFuel", "altimeter", "speed", "shields", "gear", "flightMode", "oxygen", "text", "notifications", "workflowButton"];

export function CockpitStudio() {
  const t = useT();
  const dashboard = useApp((s) => s.dashboard);
  const telemetry = useApp((s) => s.telemetry);
  const notices = useApp((s) => s.notices);
  const bootstrap = useApp((s) => s.bootstrap);
  const [msg, setMsg] = useState("");
  if (!dashboard) return <p className="text-white/40">Loading layout…</p>;

  const update = (widgets: DashboardWidget[]) => {
    useApp.setState({ dashboard: { ...dashboard, widgets } });
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-2 items-center justify-between">
        <h1 className="font-display text-4xl">{t.cockpit.title}</h1>
        <div className="flex gap-2">
          <Button
            onClick={() => {
              const w: DashboardWidget = {
                id: crypto.randomUUID(),
                type: "text",
                x: 0,
                y: 8,
                w: 4,
                h: 2,
                title: "New widget",
                text: "{{vehicle.state.name}}",
              };
              update([...dashboard.widgets, w]);
            }}
          >
            {t.cockpit.add}
          </Button>
          <Button
            variant="ghost"
            onClick={async () => {
              await api.saveDashboard("main", dashboard);
              setMsg("saved");
              await bootstrap();
            }}
          >
            {t.cockpit.save}
          </Button>
          <Link to="/dashboard" className="inline-flex items-center text-cyan-300 text-sm">
            {t.cockpit.open}
          </Link>
        </div>
      </div>
      {msg && <p className="text-xs text-orange-200">{msg}</p>}
      <div
        className="grid gap-3"
        style={{ gridTemplateColumns: `repeat(${dashboard.cols}, minmax(0, 1fr))` }}
      >
        {dashboard.widgets.map((w) => (
          <div
            key={w.id}
            style={{ gridColumn: `span ${w.w}`, minHeight: dashboard.rowHeight * w.h }}
            className="relative"
          >
            <WidgetView widget={w} telemetry={telemetry} notices={notices} />
            <select
              className="absolute top-1 right-1 max-w-[42%] bg-black/70 text-[10px] opacity-70 hover:opacity-100"
              value={w.type}
              onChange={(e) =>
                update(dashboard.widgets.map((x) => (x.id === w.id ? { ...x, type: e.target.value } : x)))
              }
            >
              {TYPES.map((ty) => (
                <option key={ty} value={ty}>
                  {ty}
                </option>
              ))}
            </select>
          </div>
        ))}
      </div>
      <p className="text-xs text-white/40">
        Pairing tokens and LAN auth are not implemented; this dashboard is local-only on the StarCore HTTP server.
      </p>
    </div>
  );
}
