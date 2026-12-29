import { cn } from "@/lib/utils";
import type { RgbDevice, RgbZone } from "@/lib/types";

export function zoneLabel(z: string | RgbZone): { id: string; name: string; ledCount: number } {
  if (typeof z === "string") return { id: z, name: z, ledCount: 0 };
  return { id: z.id, name: z.name, ledCount: z.ledCount ?? z.led_count ?? 0 };
}

export function RgbPreview({ devices }: { devices: RgbDevice[] }) {
  const show = devices.filter((d) => d.implemented);
  return (
    <div className="grid gap-4 md:grid-cols-2">
      {show.map((d) => (
        <DeviceCard key={d.id} device={d} />
      ))}
    </div>
  );
}

function DeviceCard({ device }: { device: RgbDevice }) {
  const color = device.current.color;
  const kind = device.current.kind.toLowerCase();
  const anim = kind === "pulse" ? "effect-pulse" : kind === "blink" ? "effect-blink" : "";
  const style = { background: color, opacity: device.current.brightness };
  const zones = device.zones.map(zoneLabel);
  const shape = device.kind === "keyboard" || device.kind === "mouse" || device.kind === "hotas" || device.kind === "led_strip"
    ? device.kind
    : "led_strip";
  return (
    <div className="panel p-4 space-y-3">
      <div className="flex justify-between items-center gap-2">
        <div>
          <div className="font-display tracking-wide">{device.name}</div>
          <div className="text-[10px] uppercase text-white/40">
            {device.adapter ?? "virtual"}
            {device.connected === false ? " · disconnected" : ""}
          </div>
        </div>
        <span className="text-[10px] uppercase text-white/40">{device.current.kind}</span>
      </div>
      {shape === "keyboard" && (
        <div className={cn("grid grid-cols-12 gap-1 p-2 rounded-lg bg-black/40", anim)}>
          {Array.from({ length: 36 }).map((_, i) => (
            <div key={i} className="h-3 rounded-sm" style={style} />
          ))}
        </div>
      )}
      {shape === "mouse" && (
        <div className={cn("mx-auto h-24 w-14 rounded-2xl border border-white/10 p-2", anim)}>
          <div className="h-full rounded-xl" style={style} />
        </div>
      )}
      {shape === "hotas" && (
        <div className={cn("flex items-end gap-3 justify-center h-28", anim)}>
          <div className="w-6 h-24 rounded-full" style={style} />
          <div className="w-16 h-10 rounded-md" style={style} />
        </div>
      )}
      {shape === "led_strip" && (
        <div className={cn("flex gap-1", anim)}>
          {Array.from({ length: 18 }).map((_, i) => (
            <div key={i} className="h-4 flex-1 rounded-sm" style={style} />
          ))}
        </div>
      )}
      {zones.length > 0 && (
        <div className="text-[10px] text-white/40">
          {zones.map((z) => `${z.name}${z.ledCount ? ` (${z.ledCount})` : ""}`).join(" · ")}
        </div>
      )}
    </div>
  );
}
