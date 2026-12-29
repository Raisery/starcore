import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { LogList } from "@/components/LogList";
import { ParamForm, TELEMETRY_FIELDS, defaultRgbParams } from "@/components/ParamForm";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import {
  applyCompareFieldChange,
  catalogFieldPaths,
  displayValue,
  enumOptions,
  findField,
  operatorsForField,
  parseConditionValue,
  valueKind,
  type CmpOp,
  type ParseFail,
} from "@/lib/conditionValue";
import type {
  ActionSchema,
  ActionSchemaBundle,
  ActionSpec,
  ConditionNode,
  FieldDescriptor,
  RgbDevice,
  Trigger,
  Workflow,
} from "@/lib/types";
import { useApp } from "@/store/useApp";

type T = ReturnType<typeof useT>;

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
  const lighting = useApp((s) => s.lighting);
  const refreshLighting = useApp((s) => s.refreshLighting);
  const [draft, setDraft] = useState<Workflow>(wf);
  const [msg, setMsg] = useState("");
  const [schemas, setSchemas] = useState<ActionSchemaBundle | null>(null);
  useEffect(() => {
    setDraft(wf);
  }, [wf]);
  useEffect(() => {
    void api.actionSchema().then(setSchemas).catch(() => setSchemas(null));
    void refreshLighting();
  }, [refreshLighting]);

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
                  : `Test: ${outcomes.length} actions (player intent). On Exit (rgb.restore) runs when conditions become false. Lighting Studio → Restore idle forces idle now.`,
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
          {(schemas?.triggers?.length
            ? schemas.triggers
            : [
                { kind: "telemetryChange", label: "telemetryChange", module: "workflows", params: [] },
                { kind: "gameStateChange", label: "gameStateChange", module: "workflows", params: [] },
                { kind: "timer", label: "timer", module: "workflows", params: [] },
                { kind: "manual", label: "manual", module: "workflows", params: [] },
                { kind: "virtualButton", label: "virtualButton", module: "workflows", params: [] },
                { kind: "connect", label: "connect", module: "workflows", params: [] },
                { kind: "disconnect", label: "disconnect", module: "workflows", params: [] },
                { kind: "voice", label: "voice", module: "voice", params: [] },
                { kind: "hotasButton", label: "hotasButton", module: "input", params: [] },
                { kind: "keyboardShortcut", label: "keyboardShortcut", module: "input", params: [] },
                { kind: "apiEvent", label: "apiEvent", module: "workflows", params: [] },
              ]
          ).map((s) => (
            <option key={s.kind} value={s.kind}>
              {s.label}
              {s.module === "voice" || s.module === "input" ? " (stub)" : ""}
            </option>
          ))}
        </select>
        <TriggerParams
          trigger={draft.trigger}
          schema={(schemas?.triggers ?? []).find((s) => s.kind === draft.trigger.type)}
          onChange={(trigger) => setDraft({ ...draft, trigger })}
          advancedLabel={{ show: t.wf.showJson, hide: t.wf.hideJson }}
        />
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
        <ConditionEditor
          node={draft.conditions}
          onChange={(conditions) => setDraft({ ...draft, conditions })}
          schemas={schemas?.conditions ?? []}
        />
      </div>
      <ActionList
        title={t.wf.actions}
        actions={draft.actions}
        onChange={(actions) => setDraft({ ...draft, actions })}
        schemas={schemas?.actions ?? []}
        lighting={lighting}
        advancedLabel={{ show: t.wf.showJson, hide: t.wf.hideJson }}
      />
      <ActionList
        title={t.wf.onExit}
        actions={draft.on_exit_actions}
        onChange={(on_exit_actions) => setDraft({ ...draft, on_exit_actions })}
        schemas={schemas?.actions ?? []}
        lighting={lighting}
        advancedLabel={{ show: t.wf.showJson, hide: t.wf.hideJson }}
      />
    </div>
  );
}

function asGroup(node: ConditionNode): { kind: "group"; op: "and" | "or"; children: ConditionNode[] } {
  if (node.kind === "group") return node;
  return { kind: "group", op: "and", children: [node] };
}

function TriggerParams({
  trigger,
  schema,
  onChange,
  advancedLabel,
}: {
  trigger: Trigger;
  schema: ActionSchema | undefined;
  onChange: (t: Trigger) => void;
  advancedLabel: { show: string; hide: string };
}) {
  if (!schema || schema.params.length === 0) return null;
  const params = { ...(trigger as unknown as Record<string, unknown>) };
  delete params.type;
  return (
    <div className="mt-2">
      <ParamForm
        schema={schema}
        params={params}
        devices={[]}
        advancedLabel={advancedLabel}
        onChange={(next) => onChange({ type: trigger.type, ...next } as Trigger)}
      />
    </div>
  );
}

function FieldPicker({
  catalog,
  value,
  onChange,
}: {
  catalog: FieldDescriptor[];
  value: string;
  onChange: (path: string) => void;
}) {
  const paths = catalogFieldPaths(catalog, TELEMETRY_FIELDS, value);
  const desc = findField(catalog, value);
  return (
    <select
      className="input font-mono text-xs"
      value={value}
      title={desc ? `${desc.description}${desc.unit ? ` (${desc.unit})` : ""}` : value}
      onChange={(e) => onChange(e.target.value)}
    >
      {paths.map((path) => {
        const f = findField(catalog, path);
        return (
          <option key={path} value={path} title={f?.description}>
            {path}
          </option>
        );
      })}
    </select>
  );
}

function parseFailMessage(reason: ParseFail, t: T): string {
  switch (reason) {
    case "thousands":
      return t.wf.valueThousands;
    case "integer":
      return t.wf.valueInteger;
    case "punctuation":
      return t.wf.valuePunctuation;
    default:
      return t.wf.valueInvalid;
  }
}

function CompareValueInput({
  field,
  stored,
  onChange,
  t,
}: {
  field: FieldDescriptor | undefined;
  stored: unknown;
  onChange: (value: unknown) => void;
  t: T;
}) {
  const kind = valueKind(field);
  const shown = displayValue(stored, field);
  const [draft, setDraft] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const text = draft ?? shown;

  if (kind === "bool") {
    const boolVal = stored === true || stored === "true";
    return (
      <select
        className="input"
        value={boolVal ? "true" : "false"}
        onChange={(e) => onChange(e.target.value === "true")}
      >
        <option value="true">{t.wf.boolTrue}</option>
        <option value="false">{t.wf.boolFalse}</option>
      </select>
    );
  }

  const enums = kind === "enum" ? enumOptions(field) : [];
  if (kind === "enum" && enums.length > 0) {
    const current = String(stored ?? "");
    const options = enums.includes(current) || current === "" ? enums : [current, ...enums];
    return (
      <select className="input font-mono text-xs" value={current} onChange={(e) => onChange(e.target.value)}>
        {options.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </select>
    );
  }

  const unit = kind === "ratio" ? t.wf.percent : (field?.unit ?? "");
  const inputMode = kind === "integer" ? "numeric" : kind === "string" ? "text" : "decimal";

  return (
    <div className="max-w-xs">
      <div className="flex items-center gap-1">
        <input
          className="input"
          inputMode={inputMode}
          aria-invalid={Boolean(err)}
          aria-label={field?.description ?? "value"}
          value={text}
          onChange={(e) => {
            const raw = e.target.value;
            const parsed = parseConditionValue(raw, field);
            if (parsed.ok) {
              setDraft(null);
              setErr(null);
              onChange(parsed.value);
            } else if (parsed.reason === "empty") {
              setDraft(raw);
              setErr(null);
            } else {
              setDraft(raw);
              setErr(parseFailMessage(parsed.reason, t));
            }
          }}
          onBlur={() => {
            setDraft(null);
            setErr(null);
          }}
        />
        {unit ? <span className="text-[10px] text-white/40 shrink-0">{unit}</span> : null}
      </div>
      {err ? <p className="text-[10px] text-orange-300 mt-0.5">{err}</p> : null}
    </div>
  );
}

function ConditionEditor({
  node,
  onChange,
  schemas,
}: {
  node: ConditionNode;
  onChange: (n: ConditionNode) => void;
  schemas: ActionSchema[];
}) {
  const t = useT();
  const catalog = useApp((s) => s.catalog);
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
                schemas={schemas}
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
      <div className="border border-white/10 p-2 rounded space-y-2">
        NOT
        <ConditionEditor node={node.child} schemas={schemas} onChange={(child) => onChange({ kind: "not", child })} />
      </div>
    );
  }
  const kinds = ["compare", "inList", "changed"] as const;
  const kindSelect = (
    <select
      className="input w-36"
      value={node.kind}
      onChange={(e) => onChange(conditionFrom(e.target.value, node))}
    >
      {kinds.map((k) => (
        <option key={k} value={k}>
          {schemas.find((s) => s.kind === k)?.label ?? k}
        </option>
      ))}
    </select>
  );
  if (node.kind === "compare") {
    const desc = findField(catalog, node.field);
    const ops = operatorsForField(desc);
    const shownOps: CmpOp[] = ops.includes(node.op) ? ops : [node.op, ...ops];
    return (
      <div className="space-y-2">
        <div className="grid grid-cols-[9rem_minmax(0,1fr)] gap-2 items-center">
          {kindSelect}
          <FieldPicker
            catalog={catalog}
            value={node.field}
            onChange={(field) =>
              onChange({ kind: "compare", ...applyCompareFieldChange(field, node.op, catalog) })
            }
          />
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-[9rem_14rem_minmax(0,1fr)] gap-2 items-start">
          <div className="hidden sm:block" aria-hidden />
          <select
            className="input"
            value={node.op}
            onChange={(e) => onChange({ ...node, op: e.target.value as CmpOp })}
          >
            {shownOps.map((op) => (
              <option key={op} value={op}>
                {t.wf.ops[op]}
              </option>
            ))}
          </select>
          <CompareValueInput
            key={node.field}
            field={desc}
            stored={node.value}
            t={t}
            onChange={(value) => onChange({ ...node, value })}
          />
        </div>
      </div>
    );
  }
  if (node.kind === "inList") {
    return (
      <div className="grid grid-cols-[9rem_1fr_1fr] gap-2 items-center">
        {kindSelect}
        <FieldPicker
          catalog={catalog}
          value={node.field}
          onChange={(field) => onChange({ ...node, field })}
        />
        <input
          className="input"
          placeholder="a, b, c"
          value={node.values.map((v) => String(v)).join(", ")}
          onChange={(e) =>
            onChange({
              ...node,
              values: e.target.value.split(",").map((s) => {
                const raw = s.trim();
                const n = Number(raw);
                return raw === "" || Number.isNaN(n) ? raw : n;
              }),
            })
          }
        />
      </div>
    );
  }
  if (node.kind === "changed") {
    return (
      <div className="grid grid-cols-[9rem_1fr] gap-2 items-center">
        {kindSelect}
        <FieldPicker
          catalog={catalog}
          value={node.field}
          onChange={(field) => onChange({ ...node, field })}
        />
      </div>
    );
  }
  return <pre className="text-xs">{JSON.stringify(node)}</pre>;
}

function conditionFrom(kind: string, prev: ConditionNode): ConditionNode {
  const field =
    "field" in prev && typeof prev.field === "string"
      ? prev.field
      : "vehicle.state.flight.instruments.hydrogen_fuel";
  if (kind === "inList") return { kind: "inList", field, values: [] };
  if (kind === "changed") return { kind: "changed", field };
  if (kind === "compare") {
    return {
      kind: "compare",
      field,
      op: "lt",
      value: "value" in prev ? prev.value : 0.1,
    };
  }
  return defaultCompare();
}

function ActionList({
  title,
  actions,
  onChange,
  schemas,
  lighting,
  advancedLabel,
}: {
  title: string;
  actions: ActionSpec[];
  onChange: (a: ActionSpec[]) => void;
  schemas: ActionSchema[];
  lighting: RgbDevice[];
  advancedLabel: { show: string; hide: string };
}) {
  const kinds = schemas.length
    ? schemas.map((s) => s.kind)
    : [
        "audio.play",
        "rgb.set",
        "rgb.restore",
        "notify.show",
        "dashboard.notify",
        "wait",
        "workflow.run",
        "voice.speak",
        "sc.trigger_game_action",
      ];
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
              {
                id: crypto.randomUUID(),
                kind: "notify.show",
                delay_ms: 0,
                params: defaultActionParams("notify.show", lighting),
              },
            ])
          }
        >
          +
        </Button>
      </div>
      <ul className="space-y-3">
        {actions.map((a, i) => {
          const schema = schemas.find((s) => s.kind === a.kind);
          return (
            <li key={a.id} className="rounded-lg border border-cyan-400/15 p-3 space-y-2">
              <div className="flex gap-2 items-start">
                <select
                  className="input w-56"
                  value={a.kind}
                  onChange={(e) => {
                    const kind = e.target.value;
                    const next = [...actions];
                    next[i] = { ...a, kind, params: defaultActionParams(kind, lighting) };
                    onChange(next);
                  }}
                >
                  {kinds.map((k) => (
                    <option key={k} value={k}>
                      {schemas.find((s) => s.kind === k)?.label ?? k}
                      {k === "voice.speak"
                        ? " (stub)"
                        : k === "sc.trigger_game_action"
                          ? " (player intent)"
                          : ""}
                    </option>
                  ))}
                </select>
                <button className="text-white/30 ml-auto" onClick={() => onChange(actions.filter((_, j) => j !== i))}>
                  ×
                </button>
              </div>
              <ParamForm
                schema={schema}
                params={a.params}
                devices={lighting}
                advancedLabel={advancedLabel}
                onChange={(params) => {
                  const next = [...actions];
                  next[i] = { ...a, params };
                  onChange(next);
                }}
              />
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function defaultActionParams(kind: string, lighting: RgbDevice[]): Record<string, unknown> {
  switch (kind) {
    case "rgb.set":
      return defaultRgbParams(lighting);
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
