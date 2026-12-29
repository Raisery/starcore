import { useMemo, useState } from "react";
import type { ActionSchema, ParamField, RgbDevice } from "@/lib/types";
import { zoneLabel } from "@/components/RgbPreview";

const INPUT = "w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2 text-sm";

function asRecord(params: unknown): Record<string, unknown> {
  if (params && typeof params === "object" && !Array.isArray(params)) {
    return { ...(params as Record<string, unknown>) };
  }
  return {};
}

function str(v: unknown): string {
  if (v == null) return "";
  return String(v);
}

function num(v: unknown, fallback = 0): number {
  const n = typeof v === "number" ? v : Number(v);
  return Number.isFinite(n) ? n : fallback;
}

export function ParamForm({
  schema,
  params,
  onChange,
  devices,
  advancedLabel,
}: {
  schema: ActionSchema | undefined;
  params: Record<string, unknown>;
  onChange: (next: Record<string, unknown>) => void;
  devices: RgbDevice[];
  advancedLabel: { show: string; hide: string };
}) {
  const [jsonOpen, setJsonOpen] = useState(false);
  const [jsonDraft, setJsonDraft] = useState("");
  const fields = schema?.params ?? inferFields(params);
  const rec = asRecord(params);
  const deviceId = str(rec.deviceId || rec.device_id || rec.device);
  const selected = devices.find((d) => d.id === deviceId);

  return (
    <div className="space-y-2">
      {fields.length === 0 && !jsonOpen ? (
        <p className="text-[11px] text-white/40">No parameters.</p>
      ) : null}
      <div className="grid sm:grid-cols-2 gap-2">
        {fields.map((f) => (
          <FieldControl
            key={f.key}
            field={f}
            value={rec[f.key]}
            deviceId={deviceId}
            selected={selected}
            devices={devices}
            onChange={(v) => {
              const next = { ...rec, [f.key]: v };
              if (f.key === "deviceId") {
                delete next.device;
                delete next.device_id;
                next.zone = "";
              }
              onChange(next);
            }}
          />
        ))}
      </div>
      <button
        type="button"
        className="text-[11px] text-cyan-300/80 underline"
        onClick={() => {
          if (!jsonOpen) setJsonDraft(JSON.stringify(rec, null, 2));
          setJsonOpen((o) => !o);
        }}
      >
        {jsonOpen ? advancedLabel.hide : advancedLabel.show}
      </button>
      {jsonOpen ? (
        <textarea
          className={`${INPUT} font-mono text-xs h-28`}
          value={jsonDraft || JSON.stringify(rec, null, 2)}
          onChange={(e) => {
            setJsonDraft(e.target.value);
            try {
              const parsed = JSON.parse(e.target.value) as Record<string, unknown>;
              onChange(parsed);
            } catch {
              /* keep typing */
            }
          }}
        />
      ) : null}
    </div>
  );
}

function FieldControl({
  field,
  value,
  deviceId,
  selected,
  devices,
  onChange,
}: {
  field: ParamField;
  value: unknown;
  deviceId: string;
  selected: RgbDevice | undefined;
  devices: RgbDevice[];
  onChange: (v: unknown) => void;
}) {
  const implemented = useMemo(() => devices.filter((d) => d.implemented), [devices]);
  const zones = selected ? selected.zones.map(zoneLabel) : [];
  const control = field.control;
  const label = (
    <span className="block text-white/50 mb-1">
      {field.label}
      {field.required ? " *" : ""}
    </span>
  );

  if (control === "device") {
    const virpil = implemented.find((d) => d.adapter === "virpil");
    const picked = implemented.find((d) => d.id === deviceId);
    return (
      <label className="text-xs block sm:col-span-2">
        {label}
        <select className={INPUT} value={deviceId} onChange={(e) => onChange(e.target.value)}>
          {implemented.length === 0 ? <option value="">No devices — Lighting Studio → Save & discover</option> : null}
          {implemented.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name} ({d.adapter ?? "virtual"}) — {d.id}
            </option>
          ))}
        </select>
        {virpil && picked?.adapter === "virtual" ? (
          <span className="block text-orange-200/80 mt-1">
            Virtual keyboard selected. VIRPIL LEDs need {virpil.id} (same as Lighting Studio).
          </span>
        ) : null}
      </label>
    );
  }
  if (control === "zone") {
    return (
      <label className="text-xs block">
        {label}
        <select className={INPUT} value={str(value)} onChange={(e) => onChange(e.target.value)}>
          <option value="">All zones</option>
          {zones.map((z) => (
            <option key={z.id} value={z.id}>
              {z.name}
            </option>
          ))}
        </select>
      </label>
    );
  }
  if (control === "color") {
    const hex = str(value) || "#ff0000";
    const picker = hex.startsWith("#") && (hex.length === 7 || hex.length === 4) ? hex : "#ff0000";
    return (
      <label className="text-xs block">
        {label}
        <div className="flex gap-2 items-center">
          <input type="color" value={picker} onChange={(e) => onChange(e.target.value)} />
          <input className={INPUT} value={hex} onChange={(e) => onChange(e.target.value)} />
        </div>
      </label>
    );
  }
  if (control === "brightness") {
    const n = num(value, 1);
    return (
      <label className="text-xs block">
        {label}
        <div className="flex gap-2 items-center">
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={n}
            onChange={(e) => onChange(Number(e.target.value))}
            className="flex-1"
          />
          <span className="w-10 text-right font-mono">{n.toFixed(2)}</span>
        </div>
      </label>
    );
  }
  if (control === "effect" || control === "select") {
    const opts = field.options ?? [];
    return (
      <label className="text-xs block">
        {label}
        <select className={INPUT} value={str(value)} onChange={(e) => onChange(e.target.value)}>
          {opts.map((o) => (
            <option key={o} value={o}>
              {o}
            </option>
          ))}
        </select>
      </label>
    );
  }
  if (control === "number") {
    return (
      <label className="text-xs block">
        {label}
        <input
          type="number"
          className={INPUT}
          value={str(value)}
          onChange={(e) => {
            const raw = e.target.value;
            const n = Number(raw);
            onChange(raw === "" || Number.isNaN(n) ? raw : n);
          }}
        />
      </label>
    );
  }
  if (control === "field") {
    return (
      <label className="text-xs block sm:col-span-2">
        {label}
        <select className={INPUT} value={str(value)} onChange={(e) => onChange(e.target.value || null)}>
          <option value="">(any)</option>
          {TELEMETRY_FIELDS.map((f) => (
            <option key={f} value={f}>
              {f}
            </option>
          ))}
        </select>
      </label>
    );
  }
  return (
    <label className="text-xs block sm:col-span-2">
      {label}
      <input className={INPUT} value={str(value)} onChange={(e) => onChange(e.target.value)} />
    </label>
  );
}

function inferFields(params: Record<string, unknown>): ParamField[] {
  return Object.keys(params).map((key) => ({
    key,
    label: key,
    control: "text",
  }));
}

export const TELEMETRY_FIELDS = [
  "vehicle.state.flight.instruments.hydrogen_fuel",
  "vehicle.state.flight.instruments.quantum_fuel",
  "vehicle.state.flight.instruments.altitude",
  "vehicle.state.flight.instruments.speed",
  "vehicle.state.shields.level",
  "vehicle.state.flight.state.is_landed",
  "vehicle.state.flight.settings.ifcs_coupled.active",
  "game.state",
  "actor.vitals.oxygen.current",
];

export function defaultRgbParams(devices: RgbDevice[]): Record<string, unknown> {
  const virpil = devices.find((d) => d.implemented && d.adapter === "virpil");
  const first = virpil ?? devices.find((d) => d.implemented && d.adapter !== "virtual") ?? devices.find((d) => d.implemented);
  const zone = first?.zones[0] ? zoneLabel(first.zones[0]).id : "grip";
  return {
    deviceId: first?.id ?? "keyboard",
    zone,
    color: "#ff0000",
    effect: "static",
    brightness: 1,
  };
}
