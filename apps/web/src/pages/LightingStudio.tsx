import { useState } from "react";
import { RgbPreview } from "@/components/RgbPreview";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import { useApp } from "@/store/useApp";

export function LightingStudio() {
  const t = useT();
  const lighting = useApp((s) => s.lighting);
  const [deviceId, setDeviceId] = useState("keyboard");
  const [color, setColor] = useState("#22d3ee");
  const [effect, setEffect] = useState("pulse");
  const virtual = lighting.filter((d) => d.implemented);
  const stubs = lighting.filter((d) => !d.implemented);

  return (
    <div className="space-y-6">
      <h1 className="font-display text-4xl">{t.light.title}</h1>
      <div className="panel p-4 flex flex-wrap gap-3 items-end">
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Device</span>
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={deviceId}
            onChange={(e) => setDeviceId(e.target.value)}
          >
            {virtual.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
          </select>
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Color</span>
          <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Effect</span>
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={effect}
            onChange={(e) => setEffect(e.target.value)}
          >
            <option value="static">static</option>
            <option value="pulse">pulse</option>
            <option value="blink">blink</option>
          </select>
        </label>
        <Button onClick={() => void api.previewLighting({ deviceId, color, effect })}>
          {t.light.preview}
        </Button>
        <Button variant="ghost" onClick={() => void api.resetLighting()}>
          {t.light.reset}
        </Button>
      </div>
      <div>
        <div className="hud-label mb-3">{t.light.virtual}</div>
        <RgbPreview devices={virtual} />
      </div>
      <div className="panel p-4">
        <div className="hud-label mb-3">{t.light.stubs}</div>
        <ul className="space-y-2 text-sm">
          {stubs.map((d) => (
            <li key={d.id} className="flex justify-between">
              <span>{d.name}</span>
              <Badge tone="muted">{d.stub_reason ?? d.stubReason ?? t.stub}</Badge>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
