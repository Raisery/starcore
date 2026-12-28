import { Link } from "react-router-dom";
import { Badge } from "@/components/ui/badge";
import { LogList } from "@/components/LogList";
import { RgbPreview } from "@/components/RgbPreview";
import { useT } from "@/i18n/useT";
import { fmtNum, pct } from "@/lib/utils";
import { useApp } from "@/store/useApp";

export function Overview() {
  const t = useT();
  const telemetry = useApp((s) => s.telemetry);
  const modules = useApp((s) => s.modules);
  const workflows = useApp((s) => s.workflows);
  const lighting = useApp((s) => s.lighting);
  const inst = telemetry?.vehicle?.state.flight?.instruments;
  const live = telemetry && !telemetry.meta.simulated;
  const shipMissing = live && telemetry.meta.connected && !telemetry.vehicle;

  return (
    <div className="space-y-6">
      <h1 className="font-display text-4xl tracking-wide">{t.overview.title}</h1>
      <div className="grid gap-4 md:grid-cols-3">
        <div className="panel p-4">
          <div className="hud-label">{t.overview.connection}</div>
          <p className="mt-2 text-lg">{telemetry?.meta.adapter_status ?? "—"}</p>
          <div className="mt-2 flex gap-2 flex-wrap">
            <Badge tone={telemetry?.meta.connected ? "green" : "red"}>
              {telemetry?.meta.connected ? t.connected : t.disconnected}
            </Badge>
            {telemetry?.meta.simulated && <Badge tone="orange">{t.simulated}</Badge>}
            {live && <Badge tone="cyan">{t.live}</Badge>}
            {telemetry?.meta.stale && <Badge tone="red">{t.stale}</Badge>}
          </div>
          <p className="text-xs text-white/40 mt-2">
            GameTelemetryService · 127.0.0.1:2942 · Telemetry API 5.0.4
          </p>
        </div>
        <div className="panel p-4">
          <div className="hud-label">{t.overview.ship}</div>
          {shipMissing ? (
            <p className="mt-2 text-sm text-white/50">{t.unavailable} — vehicle frame not present (on foot / menu)</p>
          ) : (
            <>
              <p className="font-display text-2xl mt-1">{telemetry?.vehicle?.state.name ?? "—"}</p>
              <p className="text-sm text-white/50">{telemetry?.vehicle?.state.class_name}</p>
              <div className="mt-3 grid grid-cols-2 gap-2 text-sm">
                <div>H2 {pct(inst?.hydrogen_fuel)}</div>
                <div>Alt {fmtNum(inst?.altitude, 0)} m</div>
                <div>Spd {fmtNum(inst?.speed, 0)} m/s</div>
                <div>Shd {pct(telemetry?.vehicle?.state.shields?.level)}</div>
              </div>
            </>
          )}
        </div>
        <div className="panel p-4">
          <div className="hud-label">{t.overview.remote}</div>
          <p className="text-sm text-white/60 mt-2">Local HTTP + WebSocket cockpit for a second screen.</p>
          <Link to="/dashboard" className="inline-block mt-3 text-cyan-300 hover:underline">
            {t.overview.openDash} →
          </Link>
        </div>
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <div className="panel p-4">
          <div className="hud-label mb-3">{t.overview.modules}</div>
          <ul className="space-y-2 text-sm">
            {modules.map((m) => (
              <li key={m.id} className="flex justify-between">
                <span>{m.name}</span>
                <Badge tone={m.implemented ? "green" : "muted"}>{m.implemented ? t.running : t.stub}</Badge>
              </li>
            ))}
          </ul>
        </div>
        <div className="panel p-4">
          <div className="hud-label mb-3">{t.overview.workflows}</div>
          <ul className="space-y-2 text-sm">
            {workflows.map((w) => (
              <li key={w.id} className="flex justify-between">
                <Link to={`/workflows/${w.id}`} className="hover:text-cyan-200">
                  {w.name}
                </Link>
                <Badge tone={w.enabled ? "green" : "muted"}>{w.enabled ? "ON" : "OFF"}</Badge>
              </li>
            ))}
          </ul>
        </div>
      </div>
      <div>
        <div className="hud-label mb-3">{t.overview.devices}</div>
        <RgbPreview devices={lighting} />
      </div>
      <div className="panel p-4">
        <div className="hud-label">{t.overview.cpu}</div>
        <p className="text-sm text-white/50 mt-2">{t.overview.cpuNote}</p>
      </div>
      <LogList />
    </div>
  );
}
