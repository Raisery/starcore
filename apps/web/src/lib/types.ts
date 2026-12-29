export type Locale = "en" | "fr";

export type FieldValue = number | boolean | string | null;

export interface Availability {
  enabled: boolean;
  active: boolean;
}

export interface VehiclePowerState {
  powerplants: boolean;
  engines: boolean;
  weapons: boolean;
  coolers: boolean;
  life_support: boolean;
  gravity_generators: boolean;
  sensors: boolean;
  shield_generators: boolean;
  shield_emitters: boolean;
}

export interface TelemetrySnapshot {
  meta: {
    source: "simulator" | "official_sdk";
    connected: boolean;
    simulated: boolean;
    stale: boolean;
    adapter_status: string;
  };
  header: { sequence: number; game_time_unix_ms: number };
  game: { state: string; menu_open: boolean; game_mode: string; debug?: { fps?: number } };
  vehicle: {
    state: {
      name: string;
      class_name: string;
      manufacturer: string;
      type: string;
      lights_enabled: boolean;
      health: number | null;
      shields: { level: number; faces: number[] } | null;
      power?: VehiclePowerState | null;
      annunciators?: Record<string, string> | null;
      doors?: { open_state: string; lock_state: string } | null;
      master_mode?: { mode: string; spooled: boolean } | null;
      quantum_travel?: {
        state: string;
        spool_ratio: number;
        calibration_ratio: number;
        destination?: { id: string; display_name: string } | null;
        eta_seconds?: number | null;
        remaining_distance_m?: number | null;
      } | null;
      flight: {
        state: { is_landed: boolean; gear: string | null; vtol: string | null; transformation?: string | null };
        settings: {
          ifcs_coupled: Availability;
          ifcs_esp?: Availability;
          ifcs_g_safe?: Availability;
          ifcs_cruise_mode?: Availability;
          ifcs_speed_limiter?: Availability;
          ifcs_core?: Availability;
          ifcs_gravity_compensation?: Availability;
        };
        instruments: {
          speed: number;
          hydrogen_fuel: number;
          quantum_fuel: number | null;
          altitude: number | null;
          radar_altitude: number;
          vertical_speed_indicator: number;
          atmospheric_density: number;
          heading: number;
          g_meter?: { current: number; max: number } | null;
          boost?: { engaged: boolean; output: number; reserves: number; critical: boolean } | null;
        };
      } | null;
    };
  } | null;
  actor: {
    vitals: {
      health: { current: number; max: number };
      oxygen: { current: number; max: number };
      hunger: { current: number; max: number };
      thirst: { current: number; max: number };
      body_temperature: { current: number; max: number };
      heart_rate: number;
      gravity?: number;
      pressure?: number;
    };
    state?: {
      locomotion?: string;
      crew_role?: string;
      seat_name?: string;
      uec_balance?: number;
      operator_mode?: string | null;
      player_name?: string;
      location?: { armistice_zone?: boolean } | null;
      tracked_contract?: { details?: { title?: string } | null } | null;
    } | null;
    environment?: {
      external_temperature: number;
      ambient_radiation_rate: number;
      breathable_atmosphere: boolean;
    } | null;
  } | null;
  weapons?: {
    preset_index?: number;
    preset_name?: string;
    weapons?: { name: string; is_powered: boolean; ready_to_fire: boolean; contained_in_preset: boolean }[];
    countermeasures?: { type: string; amount: number }[];
  } | null;
  events?: unknown;
  force_feedback?: unknown;
  turret?: unknown;
}

export interface MfdWidgetDef {
  id: string;
  title: string;
  category: string;
  description: string;
  implemented: boolean;
  stub_reason?: string | null;
  fields: string[];
  default_w: number;
  default_h: number;
}

export interface TriggerableAction {
  action_name: string;
  category: string;
  holdable: boolean;
}

export interface FieldDescriptor {
  path: string;
  ty: string;
  unit: string | null;
  description: string;
  simulated: boolean;
}

export interface Workflow {
  id: string;
  name: string;
  description: string;
  format: number;
  enabled: boolean;
  category: string;
  priority: number;
  execution_mode: "onEnter" | "onExit" | "whileTrue" | "onEvent" | "once" | "manual";
  cooldown_ms: number;
  while_interval_ms: number | null;
  hysteresis: { band: number } | null;
  trigger: Trigger;
  conditions: ConditionNode;
  actions: ActionSpec[];
  on_exit_actions: ActionSpec[];
}

export type Trigger =
  | { type: "telemetryChange"; field?: string | null }
  | { type: "gameStateChange" }
  | { type: "threshold"; field: string }
  | { type: "timer"; interval_ms: number }
  | { type: "manual" }
  | { type: "virtualButton"; id: string }
  | { type: "connect" }
  | { type: "disconnect" }
  | { type: "voice" }
  | { type: "hotasButton" }
  | { type: "keyboardShortcut" }
  | { type: "apiEvent" };

export type ConditionNode =
  | { kind: "group"; op: "and" | "or"; children: ConditionNode[] }
  | { kind: "not"; child: ConditionNode }
  | { kind: "compare"; field: string; op: "eq" | "neq" | "gt" | "lt" | "gte" | "lte"; value: unknown }
  | { kind: "inList"; field: string; values: unknown[] }
  | { kind: "changed"; field: string };

export interface ActionSpec {
  id: string;
  kind: string;
  delay_ms: number;
  params: Record<string, unknown>;
}

export interface LogEntry {
  id: string;
  ts: number;
  workflow_id: string | null;
  workflow_name: string | null;
  event: string;
  detail: string;
  ok: boolean;
}

export interface Notice {
  id: string;
  ts: number;
  level: string;
  title: string;
  body: string;
  source: string;
}

export interface RgbZone {
  id: string;
  name: string;
  ledCount?: number;
  led_count?: number;
}

export interface RgbDevice {
  id: string;
  name: string;
  kind: string;
  adapter?: string;
  connected?: boolean;
  implemented: boolean;
  stubReason?: string | null;
  stub_reason?: string | null;
  zones: Array<string | RgbZone>;
  hidPaths?: string[];
  hid_paths?: string[];
  current: {
    kind: string;
    color: string;
    brightness: number;
    speedMs?: number;
    speed_ms?: number;
  };
}

export interface LightingBridge {
  id: string;
  name: string;
  adapter: string;
  host: string;
  connected: boolean;
  implemented: boolean;
  error?: string | null;
  deviceCount?: number;
  device_count?: number;
}

export interface LightingSnapshot {
  devices: RgbDevice[];
  bridges: LightingBridge[];
}

export interface ParamField {
  key: string;
  label: string;
  control: string;
  required?: boolean;
  options?: string[];
}

export interface ActionSchema {
  kind: string;
  label: string;
  module: string;
  params: ParamField[];
}

export interface ActionSchemaBundle {
  actions: ActionSchema[];
  triggers: ActionSchema[];
  conditions: ActionSchema[];
}

export interface ModuleInfo {
  id: string;
  kind: string;
  name: string;
  description: string;
  enabled: boolean;
  status: string;
  implemented: boolean;
  capabilities: { id: string; kind: string; implemented: boolean }[];
  action_schemas?: ActionSchema[];
  trigger_schemas?: ActionSchema[];
  condition_schemas?: ActionSchema[];
}

export interface DashboardWidget {
  id: string;
  type: string;
  x: number;
  y: number;
  w: number;
  h: number;
  title: string;
  text?: string;
  workflowId?: string;
  /** Official TriggerGameAction name — player click only. */
  actionName?: string;
}

export interface Dashboard {
  id: string;
  name: string;
  cols: number;
  rowHeight: number;
  widgets: DashboardWidget[];
}
