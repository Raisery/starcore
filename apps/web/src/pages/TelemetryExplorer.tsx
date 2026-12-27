import { useMemo, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { useT } from "@/i18n/useT";
import { getPath } from "@/lib/utils";
import { useApp } from "@/store/useApp";

export function TelemetryExplorer() {
  const t = useT();
  const catalog = useApp((s) => s.catalog);
  const telemetry = useApp((s) => s.telemetry);
  const [q, setQ] = useState("");
  const rows = useMemo(() => {
    const s = q.toLowerCase();
    return catalog.filter(
      (f) =>
        f.path.toLowerCase().includes(s) ||
        f.description.toLowerCase().includes(s),
    );
  }, [catalog, q]);

  return (
    <div className="space-y-4">
      <h1 className="font-display text-4xl">{t.tel.title}</h1>
      <p className="text-sm text-white/50">{t.tel.official}</p>
      {telemetry?.meta.simulated && <Badge tone="orange">{t.simulated}</Badge>}
      <input
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder={t.tel.search}
        className="w-full bg-night-900 border border-cyan-400/20 rounded-md px-3 py-2 text-sm"
      />
      <div className="panel overflow-auto max-h-[70vh]">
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
              return (
                <tr key={f.path} className="border-t border-white/5">
                  <td className="p-3 font-mono text-cyan-200 text-xs">{f.path}</td>
                  <td className="p-3 font-mono">{fmt(v)}</td>
                  <td className="p-3 text-white/40">{f.unit ?? ""}</td>
                  <td className="p-3 text-white/50 text-xs">{f.description}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function fmt(v: unknown): string {
  if (v === undefined || v === null) return "—";
  if (typeof v === "number") return String(Math.round(v * 1000) / 1000);
  return String(v);
}
