import { useEffect, useMemo, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import type { FieldDescriptor, TriggerableAction } from "@/lib/types";
import { getPath } from "@/lib/utils";
import { useApp } from "@/store/useApp";

export function TelemetryExplorer() {
  const t = useT();
  const catalog = useApp((s) => s.catalog);
  const telemetry = useApp((s) => s.telemetry);
  const [q, setQ] = useState("");
  const [actions, setActions] = useState<TriggerableAction[]>([]);
  const [note, setNote] = useState("");
  const [msg, setMsg] = useState("");
  const rows = useMemo(() => {
    const s = q.toLowerCase();
    return expandLiveCatalog(catalog, telemetry).filter(
      (f) =>
        f.path.toLowerCase().includes(s) ||
        f.description.toLowerCase().includes(s),
    );
  }, [catalog, q, telemetry]);

  const live = telemetry && !telemetry.meta.simulated;

  useEffect(() => {
    void api.actions().then((r) => {
      setActions(r.actions ?? []);
      setNote(r.note ?? "");
    }).catch(() => setActions([]));
  }, [telemetry?.meta.source, telemetry?.meta.connected]);

  return (
    <div className="space-y-4">
      <h1 className="font-display text-4xl">{t.tel.title}</h1>
      <p className="text-sm text-white/50">{t.tel.official}</p>
      <div className="flex gap-2 flex-wrap">
        {telemetry?.meta.simulated && <Badge tone="orange">{t.simulated}</Badge>}
        {live && <Badge tone="cyan">{t.live}</Badge>}
        <Badge tone={telemetry?.meta.connected ? "green" : "red"}>
          {telemetry?.meta.connected ? t.connected : t.disconnected}
        </Badge>
        {telemetry?.meta.stale && <Badge tone="red">{t.stale}</Badge>}
      </div>
      <p className="text-xs text-white/40">{telemetry?.meta.adapter_status}</p>
      <input
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder={t.tel.search}
        className="w-full bg-night-900 border border-cyan-400/20 rounded-md px-3 py-2 text-sm"
      />
      <div className="panel overflow-auto max-h-[55vh]">
        <table className="w-full text-sm">
          <thead className="text-left text-white/40">
            <tr>
              <th className="p-3">Path</th>
              <th className="p-3">Value</th>
              <th className="p-3">Unit</th>
              <th className="p-3">Notes</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((f) => {
              const v = getPath(telemetry, f.path);
              const disconnectedLive = Boolean(live && !telemetry?.meta.connected && !f.path.startsWith("meta."));
              const missing = v === undefined || v === null || disconnectedLive;
              const stale = Boolean(telemetry?.meta.stale) && !missing;
              return (
                <tr key={f.path} className="border-t border-white/5">
                  <td className="p-3 font-mono text-cyan-200 text-xs">{f.path}</td>
                  <td className={`p-3 font-mono ${missing ? "text-white/30" : stale ? "text-orange-200" : ""}`}>
                    {missing ? t.unavailable : fmt(v)}
                  </td>
                  <td className="p-3 text-white/40">{f.unit ?? ""}</td>
                  <td className="p-3 text-white/50 text-xs">{f.description}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="panel p-4 space-y-3">
        <div className="hud-label">{t.tel.actions}</div>
        {actions.length === 0 && <p className="text-sm text-white/50">{note || t.tel.noActions}</p>}
        <ul className="space-y-2">
          {actions.map((a) => (
            <li key={a.action_name} className="flex items-center justify-between gap-2 text-sm">
              <div>
                <span className="font-mono text-cyan-200">{a.action_name}</span>
                <span className="text-white/40 ml-2">{a.category}</span>
                {a.holdable && <Badge tone="muted">holdable</Badge>}
              </div>
              <Button
                size="sm"
                variant="ghost"
                onClick={async () => {
                  try {
                    await api.triggerAction(a.action_name);
                    setMsg(`${a.action_name} sent`);
                  } catch (e) {
                    setMsg(e instanceof Error ? e.message : "error");
                  }
                }}
              >
                {t.tel.trigger}
              </Button>
            </li>
          ))}
        </ul>
        {msg && <p className="text-xs text-orange-200">{msg}</p>}
      </div>
    </div>
  );
}

function fmt(v: unknown): string {
  if (v === undefined || v === null) return "—";
  if (typeof v === "number") return String(Math.round(v * 1000) / 1000);
  return String(v);
}

/** Strip snapshot-indexed repeats, then regenerate from live list length. */
function expandLiveCatalog(catalog: FieldDescriptor[], telemetry: unknown): FieldDescriptor[] {
  const base = catalog.filter((f) => !isLiveIndexedPath(f.path));
  return [...base, ...liveIndexedRows(telemetry)];
}

function isLiveIndexedPath(path: string): boolean {
  return (
    /^weapons\.weapons\.\d+\./.test(path) ||
    /^weapons\.countermeasures\.\d+\./.test(path) ||
    /^events\.events\.\d+\.type$/.test(path) ||
    /^actor\.state\.location\.hierarchy\.\d+\./.test(path)
  );
}

function liveIndexedRows(telemetry: unknown): FieldDescriptor[] {
  const out: FieldDescriptor[] = [];
  const nWeapons = arrayLen(getPath(telemetry, "weapons.weapons"));
  for (let i = 0; i < nWeapons; i++) {
    out.push(
      row(`weapons.weapons.${i}.name`, "string", `Weapon[${i}] display name`),
      row(`weapons.weapons.${i}.is_powered`, "bool", `Weapon[${i}] has power`),
      row(`weapons.weapons.${i}.ready_to_fire`, "bool", `Weapon[${i}] ready to fire`),
      row(
        `weapons.weapons.${i}.contained_in_preset`,
        "bool",
        `Weapon[${i}] included in the active preset group`,
      ),
    );
  }
  const nCm = arrayLen(getPath(telemetry, "weapons.countermeasures"));
  for (let i = 0; i < nCm; i++) {
    out.push(
      row(`weapons.countermeasures.${i}.type`, "enum", `Countermeasure[${i}] CountermeasureType`),
      row(`weapons.countermeasures.${i}.amount`, "number", `Countermeasure[${i}] charges remaining`),
    );
  }
  const nEvents = arrayLen(getPath(telemetry, "events.events"));
  for (let i = 0; i < nEvents; i++) {
    out.push(row(`events.events.${i}.type`, "enum", `GameEventType at index ${i} (since last frame)`));
  }
  const nHier = arrayLen(getPath(telemetry, "actor.state.location.hierarchy"));
  for (let i = 0; i < nHier; i++) {
    out.push(
      row(`actor.state.location.hierarchy.${i}.id`, "string", `Star map hierarchy[${i}] id`),
      row(
        `actor.state.location.hierarchy.${i}.display_name`,
        "string",
        `Star map hierarchy[${i}] display name`,
      ),
    );
  }
  return out;
}

function arrayLen(v: unknown): number {
  return Array.isArray(v) ? v.length : 0;
}

function row(path: string, ty: string, description: string): FieldDescriptor {
  return { path, ty, unit: null, description, simulated: false };
}
