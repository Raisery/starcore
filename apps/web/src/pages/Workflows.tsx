import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { LogList } from "@/components/LogList";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import type { ActionSpec, ConditionNode, Trigger, Workflow } from "@/lib/types";
import { useApp } from "@/store/useApp";

const FIELDS = [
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

export function Workflows() {
  const t = useT();
  const { id } = useParams();
  const nav = useNavigate();
  const workflows = useApp((s) => s.workflows);
  const refresh = useApp((s) => s.refreshWorkflows);
  const [q, setQ] = useState("");
  const filtered = useMemo(
    () => workflows.filter((w) => w.name.toLowerCase().includes(q.toLowerCase()) || w.category.includes(q)),
    [workflows, q],
  );
  const current = workflows.find((w) => w.id === id);

  return (
    <div className="grid md:grid-cols-[280px_1fr] gap-4">
      <div className="space-y-3">
        <h1 className="font-display text-3xl">{t.wf.title}</h1>
        <div className="flex gap-2 flex-wrap">
          <Button
            size="sm"
            onClick={async () => {
              const wf = blankWorkflow();
              await api.saveWorkflow(wf);
              await refresh();
              nav(`/workflows/${wf.id}`);
            }}
          >
            {t.wf.new}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void api.seedFuel().then(() => refresh())}>
            {t.wf.seed}
          </Button>
        </div>
        <input
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder={t.wf.search}
          className="w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2 text-sm"
        />
        <ul className="space-y-1">
          {filtered.map((w) => (
            <li key={w.id}>
              <Link
                to={`/workflows/${w.id}`}
                className={`block panel px-3 py-2 ${w.id === id ? "border-cyan-300/50" : ""}`}
              >
                <div className="flex justify-between gap-2">
                  <span className="text-sm">{w.name}</span>
                  <Badge tone={w.enabled ? "green" : "muted"}>{w.enabled ? "ON" : "OFF"}</Badge>
                </div>
                <div className="text-[10px] text-white/40 uppercase">{w.category}</div>
              </Link>
            </li>
          ))}
          {filtered.length === 0 && <li className="text-white/40 text-sm">{t.wf.empty}</li>}
        </ul>
      </div>
      <div className="space-y-4 min-w-0">
        {current ? (
          <Editor wf={current} />
        ) : (
          <p className="text-white/40">{workflows.length ? t.wf.pick : t.wf.empty}</p>
        )}
        <LogList />
      </div>
    </div>
  );
}

function Editor({ wf }: { wf: Workflow }) {
  const t = useT();
  const refresh = useApp((s) => s.refreshWorkflows);
  const nav = useNavigate();
  const [draft, setDraft] = useState<Workflow>(wf);
  const [msg, setMsg] = useState("");
  useEffect(() => {
    setDraft(wf);
  }, [wf]);

  const save = async () => {
    await api.saveWorkflow(draft);
    await refresh();
    setMsg("saved");
  };

  return (
    <div className="panel p-4 space-y-4">
      <div className="flex flex-wrap gap-2">
        <Button onClick={() => void save()}>{t.wf.save}</Button>
        <Button
          variant="ghost"
          onClick={() =>
            void (async () => {
              const saved = await api.saveWorkflow(draft);
              await refresh();
              const r = await api.testWorkflow(saved.id);
              const outcomes = Array.isArray((r as { outcomes?: { ok?: boolean; message?: string }[] }).outcomes)
                ? (r as { outcomes: { ok?: boolean; message?: string }[] }).outcomes
                : [];
              const fail = outcomes.find((o) => o.ok === false);
              setMsg(
                fail
                  ? `Test: ${fail.message ?? "action failed"}`
                  : `Test dispatched ${outcomes.length} actions (player intent). Use Restore idle lighting to clear RGB.`,
              );
            })()
          }
        >
          {t.wf.test}
        </Button>
        <Button
          variant="ghost"
          onClick={async () => {
            const copy = await api.duplicateWorkflow(draft.id);
            await refresh();
            nav(`/workflows/${copy.id}`);
          }}
        >
          {t.wf.duplicate}
        </Button>
        <Button
          variant="danger"
          onClick={async () => {
            await api.deleteWorkflow(draft.id);
            await refresh();
            nav("/workflows");
          }}
        >
          {t.wf.delete}
        </Button>
        <Button
          variant="ghost"
          onClick={() => {
            const blob = new Blob([JSON.stringify(draft, null, 2)], { type: "application/json" });
            const a = document.createElement("a");
            a.href = URL.createObjectURL(blob);
            a.download = `${draft.name.replace(/\s+/g, "-")}.json`;
            a.click();
          }}
        >
          {t.wf.export}
        </Button>
        <label className="text-xs text-cyan-200 cursor-pointer">
          {t.wf.import}
          <input
            type="file"
            accept="application/json"
            className="hidden"
            onChange={async (e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              const parsed = JSON.parse(await file.text()) as Workflow;
              const imported = await api.importWorkflow(parsed);
              await refresh();
              nav(`/workflows/${imported.id}`);
            }}
          />
        </label>
      </div>
      {msg && <p className="text-xs text-orange-200 break-all">{msg}</p>}
      <div className="grid md:grid-cols-2 gap-3">
        <Field label={t.wf.name}>
          <input
            className="input"
            value={draft.name}
            onChange={(e) => setDraft({ ...draft, name: e.target.value })}
          />
        </Field>
        <Field label={t.wf.category}>
          <input
            className="input"
            value={draft.category}
            onChange={(e) => setDraft({ ...draft, category: e.target.value })}
          />
        </Field>
        <Field label={t.wf.priority}>
          <input
            type="number"
            className="input"
            value={draft.priority}
            onChange={(e) => setDraft({ ...draft, priority: Number(e.target.value) })}
          />
        </Field>
        <Field label={t.wf.mode}>
          <select
            className="input"
            value={draft.execution_mode}
            onChange={(e) => setDraft({ ...draft, execution_mode: e.target.value as Workflow["execution_mode"] })}
          >
            {["onEnter", "onExit", "whileTrue", "onEvent", "once", "manual"].map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>
        </Field>
        <Field label={t.wf.cooldown}>
          <input
            type="number"
            className="input"
            value={draft.cooldown_ms}
            onChange={(e) => setDraft({ ...draft, cooldown_ms: Number(e.target.value) })}
          />
        </Field>
        <Field label={t.wf.hysteresis}>
          <input
            type="number"
            step="0.01"
            className="input"
            value={draft.hysteresis?.band ?? 0}
            onChange={(e) =>
              setDraft({ ...draft, hysteresis: { band: Number(e.target.value) } })
            }
          />
        </Field>
        <label className="flex items-center gap-2 text-sm mt-6">
          <input
            type="checkbox"
            checked={draft.enabled}
            onChange={(e) => {
              setDraft({ ...draft, enabled: e.target.checked });
              void api.enableWorkflow(draft.id, e.target.checked).then(() => refresh());
            }}
          />
          {t.wf.enable}
        </label>
      </div>
      <Field label={t.wf.trigger}>
        <select
          className="input"
          value={draft.trigger.type}
          onChange={(e) => setDraft({ ...draft, trigger: triggerFrom(e.target.value) })}
        >
          {[
            "telemetryChange",
            "gameStateChange",
            "timer",
            "manual",
            "virtualButton",
            "connect",
            "disconnect",
            "voice",
            "hotasButton",
            "keyboardShortcut",
            "apiEvent",
          ].map((ty) => (
            <option key={ty} value={ty}>
              {ty}
              {["voice", "hotasButton", "keyboardShortcut", "apiEvent"].includes(ty) ? " (stub)" : ""}
            </option>
          ))}
        </select>
      </Field>
      <div>
        <div className="flex justify-between mb-2">
          <div className="hud-label">{t.wf.conditions}</div>
          <Button
            size="sm"
            variant="ghost"
            onClick={() =>
              setDraft({
                ...draft,
                conditions: {
                  kind: "group",
                  op: "and",
                  children: [...asGroup(draft.conditions).children, defaultCompare()],
                },
              })
            }
          >
            {t.wf.addCond}
          </Button>
        </div>
        <ConditionEditor node={draft.conditions} onChange={(conditions) => setDraft({ ...draft, conditions })} />
      </div>
      <ActionList
        title={t.wf.actions}
        actions={draft.actions}
        onChange={(actions) => setDraft({ ...draft, actions })}
      />
      <ActionList
        title={t.wf.onExit}
        actions={draft.on_exit_actions}
        onChange={(on_exit_actions) => setDraft({ ...draft, on_exit_actions })}
      />
    </div>
  );
}

function asGroup(node: ConditionNode): { kind: "group"; op: "and" | "or"; children: ConditionNode[] } {
  if (node.kind === "group") return node;
  return { kind: "group", op: "and", children: [node] };
}

function ConditionEditor({
  node,
  onChange,
}: {
  node: ConditionNode;
  onChange: (n: ConditionNode) => void;
}) {
  if (node.kind === "group") {
    return (
      <div className="rounded-lg border border-cyan-400/20 p-3 space-y-2">
        <select
          className="input w-32"
          value={node.op}
          onChange={(e) => onChange({ ...node, op: e.target.value as "and" | "or" })}
        >
          <option value="and">AND</option>
          <option value="or">OR</option>
        </select>
        {node.children.map((c, i) => (
          <div key={i} className="flex gap-2">
            <div className="flex-1">
              <ConditionEditor
                node={c}
                onChange={(n) => {
                  const children = [...node.children];
                  children[i] = n;
                  onChange({ ...node, children });
                }}
              />
            </div>
            <button
              className="text-white/30"
              onClick={() => onChange({ ...node, children: node.children.filter((_, j) => j !== i) })}
            >
              ×
            </button>
          </div>
        ))}
        <div className="flex gap-2">
          <Button
            size="sm"
            variant="ghost"
            onClick={() => onChange({ ...node, children: [...node.children, defaultCompare()] })}
          >
            + condition
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() =>
              onChange({
                ...node,
                children: [...node.children, { kind: "group", op: "or", children: [defaultCompare()] }],
              })
            }
          >
            + nested group
          </Button>
        </div>
      </div>
    );
  }
  if (node.kind === "not") {
    return (
      <div className="border border-white/10 p-2 rounded">
        NOT
        <ConditionEditor node={node.child} onChange={(child) => onChange({ kind: "not", child })} />
      </div>
    );
  }
  if (node.kind === "compare") {
    return (
      <div className="grid grid-cols-3 gap-2">
        <select className="input" value={node.field} onChange={(e) => onChange({ ...node, field: e.target.value })}>
          {FIELDS.map((f) => (
            <option key={f} value={f}>
              {f}
            </option>
          ))}
        </select>
        <select
          className="input"
          value={node.op}
          onChange={(e) => onChange({ ...node, op: e.target.value as typeof node.op })}
        >
          {["lt", "lte", "gt", "gte", "eq", "neq"].map((op) => (
            <option key={op} value={op}>
              {op}
            </option>
          ))}
        </select>
        <input
          className="input"
          value={String(node.value ?? "")}
          onChange={(e) => {
            const raw = e.target.value;
            const num = Number(raw);
            onChange({ ...node, value: Number.isNaN(num) || raw === "" ? raw : num });
          }}
        />
      </div>
    );
  }
  return <pre className="text-xs">{JSON.stringify(node)}</pre>;
}

function ActionList({
  title,
  actions,
  onChange,
}: {
  title: string;
  actions: ActionSpec[];
  onChange: (a: ActionSpec[]) => void;
}) {
  return (
    <div>
      <div className="flex justify-between mb-2">
        <div className="hud-label">{title}</div>
        <Button
          size="sm"
          variant="ghost"
          onClick={() =>
            onChange([
              ...actions,
              { id: crypto.randomUUID(), kind: "notify.show", delay_ms: 0, params: { title: "Alert", body: "" } },
            ])
          }
        >
          +
        </Button>
      </div>
      <ul className="space-y-2">
        {actions.map((a, i) => (
          <li key={a.id} className="grid grid-cols-[160px_1fr_auto] gap-2 items-start">
            <select
              className="input"
              value={a.kind}
              onChange={(e) => {
                const kind = e.target.value;
                const next = [...actions];
                next[i] = { ...a, kind, params: defaultActionParams(kind) };
                onChange(next);
              }}
            >
              {[
                "audio.play",
                "rgb.set",
                "rgb.restore",
                "notify.show",
                "dashboard.notify",
                "wait",
                "workflow.run",
                "voice.speak",
                "sc.trigger_game_action",
              ].map((k) => (
                <option key={k} value={k}>
                  {k}
                  {k === "voice.speak"
                    ? " (stub)"
                    : k === "sc.trigger_game_action"
                      ? " (player intent only)"
                      : ""}
                </option>
              ))}
            </select>
            <textarea
              className="input font-mono text-xs h-20"
              value={JSON.stringify(a.params)}
              onChange={(e) => {
                try {
                  const next = [...actions];
                  next[i] = { ...a, params: JSON.parse(e.target.value) as Record<string, unknown> };
                  onChange(next);
                } catch {
                  /* keep typing */
                }
              }}
            />
            <button
              className="text-white/30"
              onClick={() => onChange(actions.filter((_, j) => j !== i))}
            >
              ×
            </button>
          </li>
        ))}
      </ul>
      {actions.some((a) => a.kind === "rgb.set") && (
        <p className="text-[11px] text-white/40 mt-2 font-mono">
          rgb.set: {"{"}"deviceId":"virpil:3344:83e8","zone":"grip","color":"#ff0000","effect":"static","brightness":1{"}"} —
          Save, then Test. Ids are lowercase. Right stick: virpil:3344:43e8.
        </p>
      )}
    </div>
  );
}

function defaultActionParams(kind: string): Record<string, unknown> {
  switch (kind) {
    case "rgb.set":
      return {
        deviceId: "virpil:3344:83e8",
        zone: "grip",
        color: "#ff0000",
        effect: "static",
        brightness: 1,
      };
    case "rgb.restore":
    case "rgb.clear":
      return {};
    case "audio.play":
      return { sound: "warning", label: "Alert" };
    case "notify.show":
      return { title: "Alert", body: "" };
    case "dashboard.notify":
      return { title: "Alert", body: "" };
    case "wait":
      return { ms: 500 };
    case "workflow.run":
      return { workflowId: "" };
    case "voice.speak":
      return { text: "" };
    case "sc.trigger_game_action":
      return { name: "" };
    default:
      return {};
  }
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block text-xs space-y-1">
      <span className="text-white/50">{label}</span>
      {children}
    </label>
  );
}

function triggerFrom(type: string): Trigger {
  switch (type) {
    case "telemetryChange":
      return { type: "telemetryChange", field: null };
    case "threshold":
      return { type: "threshold", field: "vehicle.state.flight.instruments.hydrogen_fuel" };
    case "timer":
      return { type: "timer", interval_ms: 1000 };
    case "virtualButton":
      return { type: "virtualButton", id: "main" };
    case "gameStateChange":
      return { type: "gameStateChange" };
    case "manual":
      return { type: "manual" };
    case "connect":
      return { type: "connect" };
    case "disconnect":
      return { type: "disconnect" };
    case "voice":
      return { type: "voice" };
    case "hotasButton":
      return { type: "hotasButton" };
    case "keyboardShortcut":
      return { type: "keyboardShortcut" };
    default:
      return { type: "apiEvent" };
  }
}

function defaultCompare(): ConditionNode {
  return {
    kind: "compare",
    field: "vehicle.state.flight.instruments.hydrogen_fuel",
    op: "lt",
    value: 0.1,
  };
}

function blankWorkflow(): Workflow {
  return {
    id: crypto.randomUUID(),
    name: "New workflow",
    description: "",
    format: 1,
    enabled: true,
    category: "general",
    priority: 0,
    execution_mode: "onEnter",
    cooldown_ms: 0,
    while_interval_ms: null,
    hysteresis: null,
    trigger: { type: "telemetryChange", field: null },
    conditions: { kind: "group", op: "and", children: [defaultCompare()] },
    actions: [
      {
        id: crypto.randomUUID(),
        kind: "notify.show",
        delay_ms: 0,
        params: { title: "Alert", body: "" },
      },
    ],
    on_exit_actions: [],
  };
}
