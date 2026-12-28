import { cn } from "@/lib/utils";
import type { RgbDevice } from "@/lib/types";

export function RgbPreview({ devices }: { devices: RgbDevice[] }) {
  const virtual = devices.filter((d) => d.implemented);
  return (
    <div className="grid gap-4 md:grid-cols-2">
      {virtual.map((d) => (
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
  return (
    <div className="panel p-4 space-y-3">
      <div className="flex justify-between items-center">
        <div className="font-display tracking-wide">{device.name}</div>
        <span className="text-[10px] uppercase text-white/40">{device.current.kind}</span>
      </div>
      {device.kind === "keyboard" && (
        <div className={cn("grid grid-cols-12 gap-1 p-2 rounded-lg bg-black/40", anim)}>
          {Array.from({ length: 36 }).map((_, i) => (
            <div key={i} className="h-3 rounded-sm" style={style} />
          ))}
        </div>
      )}
      {device.kind === "mouse" && (
        <div className={cn("mx-auto h-24 w-14 rounded-2xl border border-white/10 p-2", anim)}>
          <div className="h-full rounded-xl" style={style} />
        </div>
      )}
      {device.kind === "hotas" && (
        <div className={cn("flex items-end gap-3 justify-center h-28", anim)}>
          <div className="w-6 h-24 rounded-full" style={style} />
          <div className="w-16 h-10 rounded-md" style={style} />
        </div>
      )}
      {device.kind === "led_strip" && (
        <div className={cn("flex gap-1", anim)}>
          {Array.from({ length: 18 }).map((_, i) => (
            <div key={i} className="h-4 flex-1 rounded-sm" style={style} />
          ))}
        </div>
      )}
    </div>
  );
}
