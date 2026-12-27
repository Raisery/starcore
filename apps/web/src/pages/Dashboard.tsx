import { useEffect } from "react";
import { WidgetView } from "@/components/Widgets";
import { Badge } from "@/components/ui/badge";
import { useT } from "@/i18n/useT";
import { useApp } from "@/store/useApp";

export function Dashboard() {
  const t = useT();
  const bootstrap = useApp((s) => s.bootstrap);
  const dashboard = useApp((s) => s.dashboard);
  const telemetry = useApp((s) => s.telemetry);
  const notices = useApp((s) => s.notices);
  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);
  if (!dashboard) return <div className="p-6 text-white/40">Connecting…</div>;

  return (
    <div className="min-h-screen bg-[#05080d] p-4">
      <div className="flex justify-between items-center mb-4">
        <div className="font-display text-2xl tracking-[0.3em] text-cyan-200">STARCORE</div>
        <div className="flex gap-2">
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
          <div key={w.id} style={{ gridColumn: `span ${w.w}`, minHeight: dashboard.rowHeight * w.h }}>
            <WidgetView widget={w} telemetry={telemetry} notices={notices} />
          </div>
        ))}
      </div>
    </div>
  );
}
