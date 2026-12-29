import { create } from "zustand";
import { api } from "@/lib/api";
import { playWarning } from "@/lib/audio";
import { wsUrl } from "@/lib/core";
import type {
  Dashboard,
  FieldDescriptor,
  LightingBridge,
  LightingSnapshot,
  Locale,
  LogEntry,
  ModuleInfo,
  Notice,
  RgbDevice,
  TelemetrySnapshot,
  Workflow,
} from "@/lib/types";

function asDevices(raw: unknown): RgbDevice[] {
  if (Array.isArray(raw)) return raw as RgbDevice[];
  if (raw && typeof raw === "object" && Array.isArray((raw as LightingSnapshot).devices)) {
    return (raw as LightingSnapshot).devices;
  }
  return [];
}

function asBridges(raw: unknown): LightingBridge[] {
  if (raw && typeof raw === "object" && Array.isArray((raw as LightingSnapshot).bridges)) {
    return (raw as LightingSnapshot).bridges;
  }
  return [];
}

interface AppState {
  locale: Locale;
  connected: boolean;
  telemetry: TelemetrySnapshot | null;
  catalog: FieldDescriptor[];
  workflows: Workflow[];
  modules: ModuleInfo[];
  lighting: RgbDevice[];
  lightingBridges: LightingBridge[];
  log: LogEntry[];
  notices: Notice[];
  dashboard: Dashboard | null;
  error: string | null;
  setLocale: (locale: Locale) => void;
  bootstrap: () => Promise<void>;
  connectWs: () => void;
  patchSim: (fields: Record<string, unknown>) => Promise<void>;
  refreshWorkflows: () => Promise<void>;
  refreshLog: () => Promise<void>;
  refreshLighting: () => Promise<void>;
}

let ws: WebSocket | null = null;
let bootTimer: ReturnType<typeof setTimeout> | null = null;

export const useApp = create<AppState>((set, get) => ({
  locale: (localStorage.getItem("starcore.locale") as Locale) || "en",
  connected: false,
  telemetry: null,
  catalog: [],
  workflows: [],
  modules: [],
  lighting: [],
  lightingBridges: [],
  log: [],
  notices: [],
  dashboard: null,
  error: null,
  setLocale: (locale) => {
    localStorage.setItem("starcore.locale", locale);
    set({ locale });
  },
  bootstrap: async () => {
    try {
      const [telemetry, catalog, workflows, modules, lighting, log, dashboard] = await Promise.all([
        api.telemetry() as Promise<TelemetrySnapshot>,
        api.catalog() as Promise<FieldDescriptor[]>,
        api.workflows(),
        api.modules() as Promise<ModuleInfo[]>,
        api.lighting(),
        api.log(),
        api.dashboard("main"),
      ]);
      if (bootTimer) {
        clearTimeout(bootTimer);
        bootTimer = null;
      }
      set({
        telemetry,
        catalog,
        workflows,
        modules,
        lighting: asDevices(lighting),
        lightingBridges: asBridges(lighting),
        log: (log.entries as LogEntry[]) ?? [],
        dashboard,
        error: null,
      });
      get().connectWs();
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to reach StarCore core" });
      if (bootTimer) clearTimeout(bootTimer);
      bootTimer = setTimeout(() => {
        void get().bootstrap();
      }, 1500);
    }
  },
  connectWs: () => {
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
    ws = new WebSocket(wsUrl());
    ws.onopen = () => set({ connected: true });
    ws.onclose = () => {
      set({ connected: false });
      setTimeout(() => get().connectWs(), 1500);
    };
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data as string) as Record<string, unknown>;
        if (msg.type === "hello") {
          set({
            telemetry: msg.telemetry as TelemetrySnapshot,
            lighting: asDevices(msg.lighting),
            connected: true,
          });
          return;
        }
        if (msg.type === "telemetry") {
          set({ telemetry: msg.snapshot as TelemetrySnapshot });
        } else if (msg.type === "workflow_log") {
          const entry = msg.entry as LogEntry;
          set({ log: [entry, ...get().log].slice(0, 200) });
        } else if (msg.type === "lighting") {
          set({ lighting: asDevices(msg.devices ?? msg.lighting) });
        } else if (msg.type === "notification") {
          const notice = msg.notice as Notice;
          const cutoff = Date.now() - 20_000;
          set({
            notices: [notice, ...get().notices.filter((n) => n.ts >= cutoff)].slice(0, 8),
          });
        } else if (msg.type === "audio") {
          void playWarning(String(msg.sound_id ?? "warning"));
        } else if (msg.type === "workflows_changed") {
          void get().refreshWorkflows();
        }
      } catch {
        /* ignore malformed */
      }
    };
  },
  patchSim: async (fields) => {
    await api.patchSim(fields);
  },
  refreshWorkflows: async () => {
    const workflows = await api.workflows();
    set({ workflows });
  },
  refreshLog: async () => {
    const log = await api.log();
    set({ log: (log.entries as LogEntry[]) ?? [] });
  },
  refreshLighting: async () => {
    const raw = await api.lighting();
    set({ lighting: asDevices(raw), lightingBridges: asBridges(raw) });
  },
}));
