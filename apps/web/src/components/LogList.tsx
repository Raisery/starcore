import { useT } from "@/i18n/useT";
import { useApp } from "@/store/useApp";

export function LogList({ limit = 12 }: { limit?: number }) {
  const t = useT();
  const log = useApp((s) => s.log);
  return (
    <div className="panel p-4">
      <div className="hud-label mb-3">{t.log}</div>
      <ul className="space-y-2 max-h-80 overflow-auto text-xs font-mono">
        {log.slice(0, limit).map((e) => (
          <li key={e.id} className={e.ok ? "text-white/70" : "text-red-300"}>
            <span className="text-white/30">{new Date(e.ts).toLocaleTimeString()}</span>{" "}
            <span className="text-cyan-300">{e.event}</span> {e.workflow_name ?? "—"} — {e.detail}
          </li>
        ))}
        {log.length === 0 && <li className="text-white/30">No runs yet.</li>}
      </ul>
    </div>
  );
}
