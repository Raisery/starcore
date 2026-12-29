import { useState } from "react";
import { getPath, gearLabel, pct, fmtNum } from "@/lib/utils";
import type { DashboardWidget, MfdWidgetDef, Notice, TelemetrySnapshot, VehiclePowerState } from "@/lib/types";
import { api } from "@/lib/api";
import { Badge } from "@/components/ui/badge";

const POWER_GROUPS: { key: keyof VehiclePowerState; label: string }[] = [
  { key: "powerplants", label: "Powerplants" },
  { key: "engines", label: "Engines" },
  { key: "weapons", label: "Weapons" },
  { key: "coolers", label: "Coolers" },
  { key: "life_support", label: "Life support" },
  { key: "gravity_generators", label: "Gravity" },
  { key: "sensors", label: "Sensors" },
  { key: "shield_generators", label: "Shld gen" },
  { key: "shield_emitters", label: "Shld emit" },
];

const IFCS_ROWS: { path: string; label: string }[] = [
  { path: "vehicle.state.flight.settings.ifcs_coupled.active", label: "Coupled" },
  { path: "vehicle.state.flight.settings.ifcs_esp.active", label: "ESP" },
  { path: "vehicle.state.flight.settings.ifcs_g_safe.active", label: "G-Safe" },
  { path: "vehicle.state.flight.settings.ifcs_cruise_mode.active", label: "Cruise" },
  { path: "vehicle.state.flight.settings.ifcs_speed_limiter.active", label: "Limiter" },
  { path: "vehicle.state.flight.settings.ifcs_core.active", label: "IFCS core" },
  { path: "vehicle.state.flight.settings.ifcs_gravity_compensation.active", label: "G-comp" },
];

const ANNUNCIATOR_KEYS = ["pwr", "wpn", "thr", "shld", "cool", "qdrv", "radr", "prox", "hit", "misl"] as const;

export function WidgetView({
  widget,
  telemetry,
  notices,
  catalog,
}: {
  widget: DashboardWidget;
  telemetry: TelemetrySnapshot | null;
  notices: Notice[];
  catalog?: MfdWidgetDef[];
}) {
  const def = catalog?.find((c) => c.id === widget.type);
  if (def && !def.implemented) {
    return <StubCard title={widget.title || def.title} reason={def.stub_reason} />;
  }

  const inst = telemetry?.vehicle?.state.flight?.instruments;
  const title = widget.title;
  const missingVehicle = !telemetry?.vehicle;

  switch (widget.type) {
    case "fuel":
      return <GaugeCard title={title} value={pct(inst?.hydrogen_fuel)} fill={Number(inst?.hydrogen_fuel ?? 0)} warn />;
    case "quantumFuel":
      return <GaugeCard title={title} value={pct(inst?.quantum_fuel)} fill={Number(inst?.quantum_fuel ?? 0)} />;
    case "altimeter":
      return <GaugeCard title={title} value={`${fmtNum(inst?.altitude, 0)} m`} fill={Math.min(1, Number(inst?.altitude ?? 0) / 20000)} />;
    case "radarAltitude":
      return (
        <GaugeCard
          title={title}
          value={`${fmtNum(inst?.radar_altitude, 0)} m`}
          fill={Math.min(1, Number(inst?.radar_altitude ?? 0) / 2000)}
        />
      );
    case "vsi":
      return <StatusCard title={title} value={`${fmtNum(inst?.vertical_speed_indicator, 1)} m/s`} />;
    case "speed":
      return <GaugeCard title={title} value={`${fmtNum(inst?.speed, 0)} m/s`} fill={Math.min(1, Number(inst?.speed ?? 0) / 400)} />;
    case "heading":
      return <StatusCard title={title} value={`${fmtNum(inst?.heading, 0)}°`} />;
    case "atmosphericDensity":
      return <StatusCard title={title} value={`${fmtNum(inst?.atmospheric_density, 2)} kg/m³`} />;
    case "boost": {
      const b = inst?.boost;
      if (!b) return <Unavailable title={title} label="boost" />;
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-xl mt-1">{b.engaged ? "ENGAGED" : "idle"}</div>
          <div className="text-xs text-white/50 mt-1">
            Out {pct(b.output)} · Res {pct(b.reserves)}
            {b.critical ? " · CRITICAL" : ""}
          </div>
          <div className="mt-2 h-1.5 rounded bg-white/10 overflow-hidden">
            <div className="h-full bg-orange-400" style={{ width: `${Math.max(0, Math.min(1, b.reserves)) * 100}%` }} />
          </div>
        </div>
      );
    }
    case "gMeter": {
      const g = inst?.g_meter;
      if (!g) return <Unavailable title={title} label="g_meter" />;
      return <StatusCard title={title} value={`${fmtNum(g.current, 1)} / ${fmtNum(g.max, 1)} G`} />;
    }
    case "gear":
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-2xl mt-2">{gearLabel(telemetry?.vehicle?.state.flight?.state.gear)}</div>
        </div>
      );
    case "vtol":
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-2xl mt-2">{gearLabel(telemetry?.vehicle?.state.flight?.state.vtol)}</div>
        </div>
      );
    case "landed":
      return (
        <StatusCard
          title={title}
          value={telemetry?.vehicle?.state.flight?.state.is_landed ? "Landed" : missingVehicle ? "—" : "Airborne"}
        />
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
    case "ifcsPanel":
      return (
        <div className="panel h-full p-3 overflow-auto">
          <div className="hud-label">{title}</div>
          <ul className="mt-2 grid grid-cols-2 gap-1 text-xs">
            {IFCS_ROWS.map((row) => {
              const v = getPath(telemetry, row.path);
              const on = v === true;
              return (
                <li key={row.path} className="flex items-center justify-between gap-2">
                  <span className="text-white/60">{row.label}</span>
                  <Badge tone={v === undefined || v === null ? "muted" : on ? "green" : "muted"}>
                    {v === undefined || v === null ? "—" : on ? "ON" : "OFF"}
                  </Badge>
                </li>
              );
            })}
          </ul>
        </div>
      );
    case "oxygen": {
      const o = telemetry?.actor?.vitals.oxygen;
      const ratio = o ? o.current / o.max : 0;
      return <GaugeCard title={title} value={pct(ratio)} fill={ratio} />;
    }
    case "actorHealth": {
      const h = telemetry?.actor?.vitals.health;
      const ratio = h ? h.current / h.max : 0;
      return <GaugeCard title={title} value={pct(ratio)} fill={ratio} warn />;
    }
    case "hunger": {
      const h = telemetry?.actor?.vitals.hunger;
      return <GaugeCard title={title} value={h ? `${fmtNum(h.current, 0)}` : "—"} fill={h ? h.current / (h.max || 100) : 0} />;
    }
    case "thirst": {
      const h = telemetry?.actor?.vitals.thirst;
      return <GaugeCard title={title} value={h ? `${fmtNum(h.current, 0)}` : "—"} fill={h ? h.current / (h.max || 100) : 0} />;
    }
    case "bodyTemp":
      return <StatusCard title={title} value={`${fmtNum(telemetry?.actor?.vitals.body_temperature.current, 1)} °C`} />;
    case "heartRate":
      return <StatusCard title={title} value={`${fmtNum(telemetry?.actor?.vitals.heart_rate, 0)} bpm`} />;
    case "vehicleHealth":
      return (
        <GaugeCard
          title={title}
          value={pct(telemetry?.vehicle?.state.health)}
          fill={Number(telemetry?.vehicle?.state.health ?? 0)}
          warn
        />
      );
    case "lights":
      return <StatusCard title={title} value={telemetry?.vehicle?.state.lights_enabled ? "ON" : missingVehicle ? "—" : "OFF"} />;
    case "shipIdentity": {
      const s = telemetry?.vehicle?.state;
      return (
        <div className="panel h-full p-3">
          <div className="hud-label">{title}</div>
          <div className="font-display text-xl mt-1">{s?.name ?? "—"}</div>
          <p className="text-xs text-white/50">{s?.class_name}</p>
          <p className="text-xs text-white/40">{s?.manufacturer}</p>
        </div>
      );
    }
    case "shields":
      return <ShieldMark title={title} telemetry={telemetry} />;
    case "power":
      return <PowerGauges title={title} power={telemetry?.vehicle?.state.power} />;
    case "doors": {
      const d = telemetry?.vehicle?.state.doors;
      if (!d) return <Unavailable title={title} label="doors" />;
      return <StatusCard title={title} value={`${shortEnum(d.open_state)} / ${shortEnum(d.lock_state)}`} />;
    }
    case "annunciators":
      return <AnnunciatorPanel title={title} telemetry={telemetry} />;
    case "masterMode": {
      const m = telemetry?.vehicle?.state.master_mode;
      if (!m) return <Unavailable title={title} label="master_mode" />;
      return <StatusCard title={title} value={`${shortEnum(m.mode)}${m.spooled ? "" : " (spooling)"}`} />;
    }
    case "quantumTravel":
      return <QuantumCard title={title} telemetry={telemetry} />;
    case "weapons":
      return <WeaponsCard title={title} telemetry={telemetry} />;
    case "countermeasures":
      return <CountermeasuresCard title={title} telemetry={telemetry} />;
    case "environment":
      return <EnvironmentCard title={title} telemetry={telemetry} />;
    case "player":
      return <PlayerCard title={title} telemetry={telemetry} />;
    case "contract": {
      const titleText = telemetry?.actor?.state?.tracked_contract?.details?.title;
      return <StatusCard title={title} value={titleText ?? "—"} />;
    }
    case "fps":
      return <StatusCard title={title} value={fmtNum(telemetry?.game.debug?.fps, 0)} />;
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
    case "gameAction":
      return <GameActionCard widget={widget} />;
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

function StatusCard({ title, value }: { title: string; value: string }) {
  return (
    <div className="panel h-full p-3">
      <div className="hud-label">{title}</div>
      <div className="font-display text-2xl mt-2">{value || "—"}</div>
    </div>
  );
}

function Unavailable({ title, label }: { title: string; label: string }) {
  return (
    <div className="panel h-full p-3">
      <div className="hud-label">{title}</div>
      <p className="text-xs text-white/40 mt-2">unavailable — {label} not in this frame</p>
    </div>
  );
}

export function StubCard({ title, reason }: { title: string; reason?: string | null }) {
  return (
    <div className="panel h-full p-3 border-dashed border-white/20">
      <div className="flex items-center justify-between gap-2">
        <div className="hud-label">{title}</div>
        <Badge tone="muted">Not implemented</Badge>
      </div>
      <p className="text-xs text-white/45 mt-2 leading-relaxed">
        {reason ?? "No documented Telemetry API 5.0.4 field for this indicator."}
      </p>
    </div>
  );
}

function shieldStroke(v: number): string {
  if (v <= 0.05) return "#ef4444";
  if (v < 0.35) return "#f97316";
  return "#22d3ee";
}

/** Arc on a circle. 0° is top, clockwise. */
function circleArc(cx: number, cy: number, r: number, startDeg: number, endDeg: number): string {
  const pt = (deg: number) => {
    const rad = ((deg - 90) * Math.PI) / 180;
    return [cx + r * Math.cos(rad), cy + r * Math.sin(rad)] as const;
  };
  const [x1, y1] = pt(startDeg);
  const [x2, y2] = pt(endDeg);
  const sweep = (endDeg - startDeg + 360) % 360;
  const large = sweep > 180 ? 1 : 0;
  return `M ${x1} ${y1} A ${r} ${r} 0 ${large} 1 ${x2} ${y2}`;
}

function ShieldMark({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const sh = telemetry?.vehicle?.state.shields;
  if (!sh) {
    return <Unavailable title={title} label="shields" />;
  }
  const faces = sh.faces ?? [];
  const n = faces.length;
  const front = n >= 1 ? faces[0] : sh.level;
  const back = n >= 2 ? faces[1] : n === 1 ? faces[0] : sh.level;
  const left = n >= 4 ? faces[2] : n === 1 ? faces[0] : sh.level;
  const right = n >= 4 ? faces[3] : n === 1 ? faces[0] : sh.level;
  const layout = n === 1 ? "bubble" : n === 2 ? "front/back" : n >= 4 ? "quadrant" : "level";
  const cx = 80;
  const cy = 72;
  const r = 46;

  const arcs =
    n >= 4
      ? [
          { d: circleArc(cx, cy, r, -45, 45), v: front },
          { d: circleArc(cx, cy, r, 45, 135), v: right },
          { d: circleArc(cx, cy, r, 135, 225), v: back },
          { d: circleArc(cx, cy, r, 225, 315), v: left },
        ]
      : n === 2
        ? [
            { d: circleArc(cx, cy, r, -90, 90), v: front },
            { d: circleArc(cx, cy, r, 90, 270), v: back },
          ]
        : null;

  return (
    <div className="panel h-full p-3 flex flex-col">
      <div className="flex items-center justify-between">
        <div className="hud-label">{title}</div>
        <span className="text-[10px] text-white/40 uppercase tracking-wider">{layout} · {pct(sh.level)}</span>
      </div>
      <svg viewBox="0 0 160 144" className="flex-1 w-full min-h-[96px] mt-1" aria-label="Shield circle around ship">
        <circle cx={cx} cy={cy} r={r} fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth="8" />
        {arcs ? (
          arcs.map((a) => (
            <path
              key={a.d}
              d={a.d}
              fill="none"
              stroke={shieldStroke(a.v)}
              strokeWidth="8"
              strokeLinecap="butt"
              opacity={0.25 + Math.max(0, Math.min(1, a.v)) * 0.75}
            />
          ))
        ) : (
          <circle
            cx={cx}
            cy={cy}
            r={r}
            fill="none"
            stroke={shieldStroke(sh.level)}
            strokeWidth="8"
            opacity={0.25 + Math.max(0, Math.min(1, sh.level)) * 0.75}
          />
        )}
        {/* Minimal ship mark: nose-up triangle, not a hull drawing. */}
        <polygon points="80,56 90,88 70,88" fill="#0b1220" stroke="#94a3b8" strokeWidth="1.5" strokeLinejoin="round" />
      </svg>
      <div className="grid grid-cols-4 gap-1 text-[10px] text-white/50 mt-1">
        <span>F {pct(front)}</span>
        <span>B {pct(back)}</span>
        <span>L {pct(left)}</span>
        <span>R {pct(right)}</span>
      </div>
    </div>
  );
}

function PowerGauges({ title, power }: { title: string; power?: VehiclePowerState | null }) {
  if (!power) {
    return <Unavailable title={title} label="power" />;
  }
  return (
    <div className="panel h-full p-3 overflow-auto">
      <div className="flex items-center justify-between gap-2">
        <div className="hud-label">{title}</div>
        <span className="text-[10px] text-white/35">on/off · API 5.0.4</span>
      </div>
      <ul className="mt-2 space-y-1.5">
        {POWER_GROUPS.map((g) => {
          const on = power[g.key];
          return (
            <li key={g.key} className="grid grid-cols-[7rem_1fr_2rem] items-center gap-2 text-xs">
              <span className="text-white/60 truncate">{g.label}</span>
              <div className="h-2 rounded bg-white/10 overflow-hidden">
                <div
                  className="h-full"
                  style={{ width: on ? "100%" : "0%", background: on ? "#22d3ee" : "transparent" }}
                />
              </div>
              <span className={on ? "text-cyan-200" : "text-white/30"}>{on ? "ON" : "OFF"}</span>
            </li>
          );
        })}
      </ul>
      <p className="text-[10px] text-white/35 mt-2">
        Analog Weapons/Shields/Engines triangle is not in Telemetry API 5.0.4.
      </p>
    </div>
  );
}

function AnnunciatorPanel({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const a = telemetry?.vehicle?.state.annunciators;
  if (!a) return <Unavailable title={title} label="annunciators" />;
  return (
    <div className="panel h-full p-3 overflow-auto">
      <div className="hud-label">{title}</div>
      <div className="mt-2 grid grid-cols-5 gap-1">
        {ANNUNCIATOR_KEYS.map((k) => {
          const raw = a[k] ?? "";
          const tone = raw.includes("MAJOR") ? "red" : raw.includes("MINOR") ? "orange" : raw.includes("OFF") ? "muted" : "green";
          return (
            <div key={k} className="text-center">
              <Badge tone={tone}>{k}</Badge>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function QuantumCard({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const q = telemetry?.vehicle?.state.quantum_travel;
  if (!q) return <Unavailable title={title} label="quantum_travel" />;
  return (
    <div className="panel h-full p-3">
      <div className="hud-label">{title}</div>
      <div className="font-display text-xl mt-1">{shortEnum(q.state)}</div>
      <p className="text-xs text-white/50 mt-1">{q.destination?.display_name ?? "no destination"}</p>
      <div className="mt-2 grid grid-cols-2 gap-1 text-xs text-white/60">
        <span>Spool {pct(q.spool_ratio)}</span>
        <span>Cal {pct(q.calibration_ratio)}</span>
        <span>ETA {q.eta_seconds != null ? `${fmtNum(q.eta_seconds, 0)} s` : "—"}</span>
        <span>Dist {q.remaining_distance_m != null ? `${fmtNum(q.remaining_distance_m, 0)} m` : "—"}</span>
      </div>
    </div>
  );
}

function WeaponsCard({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const w = telemetry?.weapons;
  if (!w) return <Unavailable title={title} label="weapons" />;
  return (
    <div className="panel h-full p-3 overflow-auto">
      <div className="hud-label">{title}</div>
      <p className="text-sm mt-1">{w.preset_name || "—"}</p>
      <ul className="mt-2 space-y-1 text-xs">
        {(w.weapons ?? []).map((item, i) => (
          <li key={`${item.name}-${i}`} className="flex justify-between gap-2">
            <span className="truncate">{item.name}</span>
            <span className="text-white/50">
              {item.is_powered ? "PWR" : "off"} {item.ready_to_fire ? "RDY" : ""}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function CountermeasuresCard({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const cms = telemetry?.weapons?.countermeasures;
  if (!telemetry?.weapons) return <Unavailable title={title} label="weapons" />;
  return (
    <div className="panel h-full p-3">
      <div className="hud-label">{title}</div>
      <ul className="mt-2 space-y-1 text-sm">
        {(cms ?? []).map((c, i) => (
          <li key={i} className="flex justify-between">
            <span>{shortEnum(c.type)}</span>
            <span className="font-display">{c.amount}</span>
          </li>
        ))}
        {(cms ?? []).length === 0 && <li className="text-white/40 text-xs">no pods in this frame</li>}
      </ul>
    </div>
  );
}

function EnvironmentCard({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const e = telemetry?.actor?.environment;
  const v = telemetry?.actor?.vitals;
  if (!e && v?.gravity == null) return <Unavailable title={title} label="environment" />;
  return (
    <div className="panel h-full p-3 text-xs space-y-1">
      <div className="hud-label">{title}</div>
      <p>Temp {fmtNum(e?.external_temperature, 1)} °C</p>
      <p>Rad {fmtNum(e?.ambient_radiation_rate, 2)}</p>
      <p>Air {e?.breathable_atmosphere ? "breathable" : e ? "unbreathable" : "—"}</p>
      <p>G {fmtNum(v?.gravity, 2)} · {fmtNum(v?.pressure, 2)} atm</p>
    </div>
  );
}

function PlayerCard({ title, telemetry }: { title: string; telemetry: TelemetrySnapshot | null }) {
  const s = telemetry?.actor?.state;
  if (!s) return <Unavailable title={title} label="actor.state" />;
  return (
    <div className="panel h-full p-3 text-xs space-y-1">
      <div className="hud-label">{title}</div>
      <p className="font-display text-lg">{s.player_name || "—"}</p>
      <p>{s.seat_name || "—"} · {shortEnum(s.crew_role)}</p>
      <p>{shortEnum(s.locomotion)} · {shortEnum(s.operator_mode)}</p>
      <p>{fmtNum(s.uec_balance, 0)} aUEC {s.location?.armistice_zone ? "· armistice" : ""}</p>
    </div>
  );
}

function GameActionCard({ widget }: { widget: DashboardWidget }) {
  const [msg, setMsg] = useState("");
  const [busy, setBusy] = useState(false);
  const name = widget.actionName?.trim();
  return (
    <div className="panel h-full p-3 flex flex-col justify-between">
      <div>
        <div className="hud-label">{widget.title}</div>
        <p className="text-[10px] text-white/40 mt-1">Player intent only — never automatic</p>
        <p className="font-mono text-xs mt-2 text-cyan-200">{name || "no action_name"}</p>
      </div>
      <button
        disabled={!name || busy}
        className="mt-2 h-9 rounded bg-cyan-400 text-night-950 font-display disabled:opacity-40"
        onClick={async () => {
          if (!name) return;
          setBusy(true);
          setMsg("");
          try {
            await api.triggerAction(name);
            setMsg("sent");
          } catch (e) {
            setMsg(e instanceof Error ? e.message : "failed");
          } finally {
            setBusy(false);
          }
        }}
      >
        TRIGGER
      </button>
      {msg && <p className="text-[10px] text-orange-200 mt-1">{msg}</p>}
    </div>
  );
}

function shortEnum(v: unknown): string {
  const s = String(v ?? "");
  if (!s) return "—";
  const parts = s.split("_");
  const last = parts[parts.length - 1];
  return last ? last.charAt(0) + last.slice(1).toLowerCase() : s;
}
