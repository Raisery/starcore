import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { WidgetView } from "@/components/Widgets";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import type { Dashboard, DashboardWidget, MfdWidgetDef } from "@/lib/types";
import { useApp } from "@/store/useApp";

const CATEGORY_ORDER = ["flight", "vehicle", "combat", "actor", "starcore", "unimplemented"];

export function CockpitStudio() {
  const t = useT();
  const dashboards = useApp((s) => s.dashboards);
  const dashboard = useApp((s) => s.dashboard);
  const activeDashboardId = useApp((s) => s.activeDashboardId);
  const telemetry = useApp((s) => s.telemetry);
  const notices = useApp((s) => s.notices);
  const catalog = useApp((s) => s.mfdCatalog);
  const workflows = useApp((s) => s.workflows);
  const setActiveDashboard = useApp((s) => s.setActiveDashboard);
  const refreshDashboards = useApp((s) => s.refreshDashboards);
  const [msg, setMsg] = useState("");
  const [q, setQ] = useState("");
  const [rename, setRename] = useState("");
  const [actions, setActions] = useState<{ action_name: string; category: string }[]>([]);

  const groups = useMemo(() => {
    const s = q.toLowerCase();
    const filtered = catalog.filter(
      (w) =>
        w.id.toLowerCase().includes(s) ||
        w.title.toLowerCase().includes(s) ||
        w.description.toLowerCase().includes(s),
    );
    return CATEGORY_ORDER.map((cat) => ({
      cat,
      items: filtered.filter((w) => w.category === cat),
    })).filter((g) => g.items.length > 0);
  }, [catalog, q]);

  if (!dashboard) return <p className="text-white/40">Loading presets…</p>;

  const update = (next: Dashboard) => {
    useApp.setState({
      dashboard: next,
      dashboards: dashboards.map((d) => (d.id === next.id ? next : d)),
    });
  };

  const updateWidgets = (widgets: DashboardWidget[]) => {
    update({ ...dashboard, widgets });
  };

  const addWidget = (def: MfdWidgetDef) => {
    const w: DashboardWidget = {
      id: crypto.randomUUID(),
      type: def.id,
      x: 0,
      y: 0,
      w: def.default_w,
      h: def.default_h,
      title: def.title,
      ...(def.id === "text" ? { text: "{{vehicle.state.name}}" } : {}),
    };
    updateWidgets([...dashboard.widgets, w]);
  };

  const patchWidget = (id: string, patch: Partial<DashboardWidget>) => {
    updateWidgets(dashboard.widgets.map((x) => (x.id === id ? { ...x, ...patch } : x)));
  };

  const save = async () => {
    await api.saveDashboard(dashboard.id, dashboard);
    const settings = await api.settings();
    await api.saveSettings({ ...settings, activeDashboardId: dashboard.id });
    setMsg(t.cockpit.saved);
    await refreshDashboards();
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-2 items-center justify-between">
        <h1 className="font-display text-4xl">{t.cockpit.title}</h1>
        <div className="flex gap-2 items-center">
          {msg && <span className="text-xs text-orange-200">{msg}</span>}
          <Button onClick={() => void save()}>{t.cockpit.save}</Button>
          <Link
            to="/dashboard"
            className="inline-flex items-center text-cyan-300 text-sm"
            onClick={() => void save()}
          >
            {t.cockpit.open}
          </Link>
        </div>
      </div>
      <p className="text-sm text-white/50">{t.cockpit.hint}</p>

      <div className="grid gap-4 xl:grid-cols-[16rem_minmax(0,1fr)_18rem]">
        <aside className="panel p-3 space-y-2 h-fit">
          <div className="hud-label">{t.cockpit.presets}</div>
          <ul className="space-y-1">
            {dashboards.map((d) => (
              <li key={d.id}>
                <button
                  className={`w-full text-left px-2 py-1.5 rounded text-sm ${
                    d.id === activeDashboardId ? "bg-cyan-400/15 text-cyan-100" : "hover:bg-white/5"
                  }`}
                  onClick={() => {
                    setActiveDashboard(d.id);
                    setRename(d.name);
                    setMsg("");
                  }}
                >
                  {d.name}
                  <span className="block text-[10px] text-white/35">{d.widgets.length} widgets</span>
                </button>
              </li>
            ))}
          </ul>
          <Button
            size="sm"
            variant="ghost"
            className="w-full"
            onClick={async () => {
              const created = await api.createDashboard(t.cockpit.newPreset);
              await refreshDashboards();
              setActiveDashboard(created.id);
              setRename(created.name);
              setMsg("");
            }}
          >
            {t.cockpit.newPreset}
          </Button>
          <input
            className="input text-xs"
            value={rename || dashboard.name}
            onChange={(e) => {
              setRename(e.target.value);
              update({ ...dashboard, name: e.target.value });
            }}
          />
          <Button
            size="sm"
            variant="ghost"
            className="w-full"
            onClick={async () => {
              const copy = await api.createDashboard(`${dashboard.name} copy`);
              const cloned: Dashboard = {
                ...dashboard,
                id: copy.id,
                name: copy.name,
                widgets: dashboard.widgets.map((w) => ({ ...w, id: crypto.randomUUID() })),
              };
              await api.saveDashboard(copy.id, cloned);
              await refreshDashboards();
              setActiveDashboard(copy.id);
            }}
          >
            {t.cockpit.duplicate}
          </Button>
          <Button
            size="sm"
            variant="danger"
            className="w-full"
            disabled={dashboards.length <= 1}
            onClick={async () => {
              await api.deleteDashboard(dashboard.id);
              await refreshDashboards();
              setMsg("");
            }}
          >
            {t.cockpit.delete}
          </Button>
        </aside>

        <div className="space-y-3 min-w-0">
          <div
            className="grid gap-3"
            style={{ gridTemplateColumns: `repeat(${dashboard.cols}, minmax(0, 1fr))` }}
          >
            {dashboard.widgets.map((w) => {
              const def = catalog.find((c) => c.id === w.type);
              return (
                <div
                  key={w.id}
                  style={{ gridColumn: `span ${Math.min(w.w, dashboard.cols)}` }}
                  className="flex flex-col gap-1 self-start"
                >
                  <div className="flex flex-wrap items-center gap-1 text-[10px]">
                    <select
                      className="bg-night-900 border border-cyan-400/20 rounded px-1 py-0.5 max-w-[70%]"
                      value={w.type}
                      onChange={(e) => {
                        const next = catalog.find((c) => c.id === e.target.value);
                        patchWidget(w.id, {
                          type: e.target.value,
                          title: next?.title ?? w.title,
                          w: next?.default_w ?? w.w,
                          h: next?.default_h ?? w.h,
                        });
                      }}
                    >
                      {catalog.map((ty) => (
                        <option key={ty.id} value={ty.id}>
                          {ty.implemented ? ty.title : `${ty.title} (stub)`}
                        </option>
                      ))}
                    </select>
                    <button className="px-1 border border-white/15 rounded" onClick={() => patchWidget(w.id, { w: Math.max(1, w.w - 1) })}>
                      −w
                    </button>
                    <button className="px-1 border border-white/15 rounded" onClick={() => patchWidget(w.id, { w: Math.min(12, w.w + 1) })}>
                      +w
                    </button>
                    <button className="px-1 border border-white/15 rounded" onClick={() => patchWidget(w.id, { h: Math.max(1, w.h - 1) })}>
                      −h
                    </button>
                    <button className="px-1 border border-white/15 rounded" onClick={() => patchWidget(w.id, { h: Math.min(8, w.h + 1) })}>
                      +h
                    </button>
                    <button
                      className="px-1 border border-red-400/40 text-red-300 rounded"
                      onClick={() => updateWidgets(dashboard.widgets.filter((x) => x.id !== w.id))}
                    >
                      ×
                    </button>
                    {def && !def.implemented && <Badge tone="muted">{t.stub}</Badge>}
                  </div>
                  <div style={{ minHeight: dashboard.rowHeight * w.h }}>
                    <WidgetView widget={w} telemetry={telemetry} notices={notices} catalog={catalog} />
                  </div>
                  {w.type === "text" && (
                    <input
                      className="input text-[10px]"
                      value={w.text ?? ""}
                      onChange={(e) => patchWidget(w.id, { text: e.target.value })}
                    />
                  )}
                  {w.type === "workflowButton" && (
                    <select
                      className="input text-[10px]"
                      value={w.workflowId ?? ""}
                      onChange={(e) => patchWidget(w.id, { workflowId: e.target.value })}
                    >
                      <option value="">workflow…</option>
                      {workflows.map((wf) => (
                        <option key={wf.id} value={wf.id}>
                          {wf.name}
                        </option>
                      ))}
                    </select>
                  )}
                  {w.type === "gameAction" && (
                    <select
                      className="input text-[10px]"
                      value={w.actionName ?? ""}
                      onFocus={() => {
                        void api.actions().then((r) => setActions(r.actions ?? []));
                      }}
                      onChange={(e) => patchWidget(w.id, { actionName: e.target.value })}
                    >
                      <option value="">{t.cockpit.pickAction}</option>
                      {actions.map((a) => (
                        <option key={a.action_name} value={a.action_name}>
                          {a.action_name}
                        </option>
                      ))}
                      {w.actionName && !actions.some((a) => a.action_name === w.actionName) && (
                        <option value={w.actionName}>{w.actionName}</option>
                      )}
                    </select>
                  )}
                </div>
              );
            })}
          </div>
          {dashboard.widgets.length === 0 && (
            <p className="text-sm text-white/40">{t.cockpit.empty}</p>
          )}
        </div>

        <aside className="panel p-3 space-y-2 h-fit max-h-[80vh] overflow-auto">
          <div className="hud-label">{t.cockpit.catalog}</div>
          <input
            className="input text-xs"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder={t.cockpit.search}
          />
          {groups.map((g) => (
            <div key={g.cat} className="space-y-1">
              <div className="text-[10px] uppercase tracking-widest text-white/35 pt-2">{g.cat}</div>
              {g.items.map((item) => (
                <button
                  key={item.id}
                  className="w-full text-left rounded border border-white/10 px-2 py-1.5 hover:border-cyan-400/40"
                  onClick={() => addWidget(item)}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm">{item.title}</span>
                    {!item.implemented && <Badge tone="muted">{t.stub}</Badge>}
                  </div>
                  <p className="text-[10px] text-white/40 leading-snug mt-0.5">{item.description}</p>
                </button>
              ))}
            </div>
          ))}
        </aside>
      </div>
      <p className="text-xs text-white/40">{t.cockpit.localOnly}</p>
    </div>
  );
}
