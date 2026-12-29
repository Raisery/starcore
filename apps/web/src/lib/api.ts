import { apiUrl } from "./core";
import type { ActionSchemaBundle, Dashboard, MfdWidgetDef, Workflow } from "./types";

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(apiUrl(path), {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...(init?.headers ?? {}),
    },
  });
  if (!res.ok) {
    let msg = res.statusText;
    try {
      const body = (await res.json()) as { error?: string };
      if (body.error) msg = body.error;
    } catch {
      /* ignore */
    }
    throw new Error(msg);
  }
  return res.json() as Promise<T>;
}

export const api = {
  health: () => req("/api/health"),
  modules: () => req("/api/modules"),
  actionSchema: () => req<ActionSchemaBundle>("/api/action-schema"),
  telemetry: () => req("/api/telemetry"),
  catalog: () => req("/api/telemetry/catalog"),
  patchSim: (fields: Record<string, unknown>) =>
    req("/api/telemetry/sim", { method: "PATCH", body: JSON.stringify({ fields }) }),
  setAdapter: (kind: string) =>
    req("/api/telemetry/adapter", { method: "POST", body: JSON.stringify({ kind }) }),
  actions: () => req<{ actions: { action_name: string; category: string; holdable: boolean }[]; note?: string }>("/api/telemetry/actions"),
  triggerAction: (action_name: string, hold_ms?: number) =>
    req("/api/telemetry/actions", {
      method: "POST",
      body: JSON.stringify({ action_name, hold_ms }),
    }),
  workflows: () => req<Workflow[]>("/api/workflows"),
  saveWorkflow: (wf: Workflow) =>
    req<Workflow>("/api/workflows", { method: "PUT", body: JSON.stringify(wf) }),
  deleteWorkflow: (id: string) =>
    req(`/api/workflows/${id}`, { method: "DELETE" }),
  duplicateWorkflow: (id: string) =>
    req<Workflow>(`/api/workflows/${id}/duplicate`, { method: "POST" }),
  enableWorkflow: (id: string, enabled: boolean) =>
    req<Workflow>(`/api/workflows/${id}/enable`, {
      method: "POST",
      body: JSON.stringify({ enabled }),
    }),
  testWorkflow: (id: string) =>
    req(`/api/workflows/${id}/test`, { method: "POST" }),
  seedFuel: () => req<Workflow>("/api/workflows/seed-fuel", { method: "POST" }),
  importWorkflow: (wf: Workflow) =>
    req<Workflow>("/api/workflows/import", { method: "POST", body: JSON.stringify(wf) }),
  log: () => req<{ entries: unknown[] }>("/api/log"),
  clearLog: () => req("/api/log", { method: "DELETE" }),
  lighting: () => req("/api/lighting"),
  previewLighting: (body: Record<string, unknown>) =>
    req("/api/lighting/preview", { method: "POST", body: JSON.stringify(body) }),
  resetLighting: () => req("/api/lighting/reset", { method: "POST" }),
  discoverLighting: () => req("/api/lighting/discover", { method: "POST" }),
  virpilRaw: (body: { deviceId?: string; hex?: string }) =>
    req<{
      ok: boolean;
      deviceId?: string;
      path?: string;
      hex?: string;
      bytes?: number;
      pythonRedHex?: string;
      matchesPythonRed?: boolean;
      error?: string | null;
    }>("/api/lighting/virpil/raw", { method: "POST", body: JSON.stringify(body) }),
  mfdCatalog: () => req<{ widgets: MfdWidgetDef[] }>("/api/mfd/catalog"),
  dashboards: () => req<{ items: Dashboard[] }>("/api/dashboards"),
  dashboard: (id: string) => req<Dashboard>(`/api/dashboards/${id}`),
  createDashboard: (name: string) =>
    req<Dashboard>("/api/dashboards", { method: "POST", body: JSON.stringify({ name }) }),
  saveDashboard: (id: string, dash: Dashboard) =>
    req<Dashboard>(`/api/dashboards/${id}`, { method: "PUT", body: JSON.stringify(dash) }),
  deleteDashboard: (id: string) =>
    req(`/api/dashboards/${id}`, { method: "DELETE" }),
  settings: () => req<Record<string, unknown>>("/api/settings"),
  saveSettings: (s: Record<string, unknown>) =>
    req("/api/settings", { method: "PUT", body: JSON.stringify(s) }),
  devices: () => req("/api/devices"),
  profiles: () => req("/api/profiles"),
  saveProfiles: (p: unknown) =>
    req("/api/profiles", { method: "PUT", body: JSON.stringify(p) }),
  dashboardButton: (workflowId: string) =>
    req("/api/dashboard/button", { method: "POST", body: JSON.stringify({ workflowId }) }),
};
