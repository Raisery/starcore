import { getPath, gearLabel, pct, fmtNum } from "@/lib/utils";
import type { DashboardWidget, Notice, TelemetrySnapshot } from "@/lib/types";
import { api } from "@/lib/api";

export function WidgetView({
  widget,
  telemetry,
  notices,
}: {
  widget: DashboardWidget;
  telemetry: TelemetrySnapshot | null;
  notices: Notice[];
}) {
  const inst = telemetry?.vehicle?.state.flight?.instruments;
  const title = widget.title;
  switch (widget.type) {
    case "fuel":
      return <GaugeCard title={title} value={pct(inst?.hydrogen_fuel)} fill={Number(inst?.hydrogen_fuel ?? 0)} warn />;
    case "quantumFuel":
      return <GaugeCard title={title} value={pct(inst?.quantum_fuel)} fill={Number(inst?.quantum_fuel ?? 0)} />;
    case "altimeter":
      return <GaugeCard title={title} value={`${fmtNum(inst?.altitude, 0)} m`} fill={Math.min(1, Number(inst?.altitude ?? 0) / 20000)} />;
    case "speed":
      return <GaugeCard title={title} value={`${fmtNum(inst?.speed, 0)} m/s`} fill={Math.min(1, Number(inst?.speed ?? 0) / 400)} />;
    case "shields":
      return <GaugeCard title={title} value={pct(telemetry?.vehicle?.state.shields?.level)} fill={Number(telemetry?.vehicle?.state.shields?.level ?? 0)} />;
    case "gear":
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-2xl mt-2">{gearLabel(telemetry?.vehicle?.state.flight?.state.gear)}</div>
        </div>
      );
    case "flightMode": {
      const coupled = telemetry?.vehicle?.state.flight?.settings.ifcs_coupled.active;
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-2xl mt-2">{coupled ? "Coupled" : "Decoupled"}</div>
        </div>
      );
    }
    case "oxygen": {
      const o = telemetry?.actor?.vitals.oxygen;
      const ratio = o ? o.current / o.max : 0;
      return <GaugeCard title={title} value={pct(ratio)} fill={ratio} />;
    }
    case "text": {
      const raw = widget.text ?? "";
      const text = raw.replace(/\{\{([^}]+)\}\}/g, (_, p: string) => String(getPath(telemetry, p.trim()) ?? "—"));
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="mt-2 text-lg">{text}</div>
        </div>
      );
    }
    case "notifications":
      return (
        <div className="panel h-full p-3 overflow-auto">
          <div className="hud-label">{title}</div>
          <ul className="mt-2 space-y-1 text-xs">
            {notices.slice(0, 5).map((n) => (
              <li key={n.id} className="text-orange-200">
                {n.title}: {n.body}
              </li>
            ))}
          </ul>
        </div>
      );
    case "workflowButton":
      return (
        <div className="panel h-full p-3 flex flex-col justify-between">
          <div className="hud-label">{title}</div>
          <button
            className="mt-2 h-9 rounded bg-cyan-400 text-night-950 font-display"
            onClick={() => widget.workflowId && void api.dashboardButton(widget.workflowId)}
          >
            RUN
          </button>
        </div>
      );
    default:
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="text-white/40 text-xs mt-2">Unknown widget {widget.type}</div>
        </div>
      );
  }
}

function GaugeCard({ title, value, fill, warn }: { title: string; value: string; fill: number; warn?: boolean }) {
  const color = warn && fill < 0.1 ? "#ef4444" : "#22d3ee";
  return (
    <div className="panel h-full p-3">
      <div className="hud-label">{title}</div>
      <div className="font-display text-3xl mt-1">{value}</div>
      <div className="mt-2 h-1.5 rounded bg-white/10 overflow-hidden">
        <div className="h-full" style={{ width: `${Math.max(0, Math.min(1, fill)) * 100}%`, background: color }} />
      </div>
    </div>
  );
}
