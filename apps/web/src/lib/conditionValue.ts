import type { FieldDescriptor } from "./types";

export type CmpOp = "eq" | "neq" | "gt" | "lt" | "gte" | "lte";

export const ALL_CMP_OPS: readonly CmpOp[] = ["eq", "neq", "lt", "lte", "gt", "gte"];

export type ValueKind = "ratio" | "integer" | "float" | "bool" | "enum" | "string";

export type ParseFail = "empty" | "thousands" | "integer" | "nan" | "punctuation";

export type ParseResult = { ok: true; value: unknown } | { ok: false; reason: ParseFail };

const INTEGER_UNITS = new Set(["ms", "bpm", "auec"]);

/** Official Telemetry API 5.0.4 protobuf enum names, keyed by catalog path. */
const ENUM_BY_PATH: Record<string, readonly string[]> = {
  "game.state": [
    "GAME_STATE_UNSPECIFIED",
    "GAME_STATE_FRONT_END",
    "GAME_STATE_LOADING",
    "GAME_STATE_IN_GAME",
  ],
  "vehicle.state.type": [
    "VEHICLE_TYPE_UNSPECIFIED",
    "VEHICLE_TYPE_SPACESHIP",
    "VEHICLE_TYPE_GROUND",
    "VEHICLE_TYPE_GRAVLEV",
    "VEHICLE_TYPE_BOAT",
  ],
  "vehicle.state.flight.state.gear": deploymentStates(),
  "vehicle.state.flight.state.vtol": deploymentStates(),
  "vehicle.state.flight.state.transformation": deploymentStates(),
  "vehicle.state.master_mode.mode": [
    "VEHICLE_MASTER_MODE_UNSPECIFIED",
    "VEHICLE_MASTER_MODE_NAVIGATION",
    "VEHICLE_MASTER_MODE_SCM",
    "VEHICLE_MASTER_MODE_STEALTH",
  ],
  "vehicle.state.quantum_travel.state": [
    "QUANTUM_TRAVEL_STATE_UNSPECIFIED",
    "QUANTUM_TRAVEL_STATE_OFF",
    "QUANTUM_TRAVEL_STATE_IDLE",
    "QUANTUM_TRAVEL_STATE_ALIGNING",
    "QUANTUM_TRAVEL_STATE_TRAVELING",
    "QUANTUM_TRAVEL_STATE_COOLDOWN",
  ],
  "actor.state.locomotion": [
    "ACTOR_LOCOMOTION_STATE_UNSPECIFIED",
    "ACTOR_LOCOMOTION_STATE_ON_FOOT",
    "ACTOR_LOCOMOTION_STATE_EVA",
    "ACTOR_LOCOMOTION_STATE_SEATED",
  ],
  "actor.state.crew_role": [
    "ACTOR_CREW_ROLE_UNSPECIFIED",
    "ACTOR_CREW_ROLE_PILOT",
    "ACTOR_CREW_ROLE_GUNNER",
    "ACTOR_CREW_ROLE_CREW",
  ],
  "meta.source": ["simulator", "official_sdk"],
};

function deploymentStates(): readonly string[] {
  return [
    "VEHICLE_COMPONENT_DEPLOYMENT_STATE_UNSPECIFIED",
    "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED",
    "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYING",
    "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED",
    "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTING",
  ];
}

/** Official catalog rows for the seed/demo fields when `/api/telemetry/catalog` is not loaded yet. */
const FALLBACK_CATALOG: FieldDescriptor[] = [
  {
    path: "vehicle.state.flight.instruments.hydrogen_fuel",
    ty: "number",
    unit: "ratio",
    description: "Hydrogen fuel 0.0–1.0",
    simulated: true,
  },
  {
    path: "vehicle.state.flight.instruments.quantum_fuel",
    ty: "number",
    unit: "ratio",
    description: "Quantum fuel 0.0–1.0",
    simulated: true,
  },
  {
    path: "vehicle.state.flight.instruments.altitude",
    ty: "number",
    unit: "m",
    description: "Altitude above sea level (near a planet)",
    simulated: true,
  },
  {
    path: "vehicle.state.flight.instruments.speed",
    ty: "number",
    unit: "m/s",
    description: "Current speed",
    simulated: true,
  },
  {
    path: "vehicle.state.shields.level",
    ty: "number",
    unit: "ratio",
    description: "Overall shield level 0.0–1.0",
    simulated: true,
  },
  {
    path: "vehicle.state.flight.state.is_landed",
    ty: "bool",
    unit: null,
    description: "Vehicle resting on a surface",
    simulated: true,
  },
  {
    path: "vehicle.state.flight.settings.ifcs_coupled.active",
    ty: "bool",
    unit: null,
    description: "IFCS coupled (active) vs decoupled",
    simulated: true,
  },
  {
    path: "game.state",
    ty: "enum",
    unit: null,
    description: "Official GameState enum name",
    simulated: true,
  },
  {
    path: "actor.vitals.oxygen.current",
    ty: "number",
    unit: null,
    description: "Blood oxygen current",
    simulated: true,
  },
];

export function findField(
  catalog: FieldDescriptor[],
  path: string,
): FieldDescriptor | undefined {
  return catalog.find((f) => f.path === path) ?? FALLBACK_CATALOG.find((f) => f.path === path);
}

export function fieldType(field: FieldDescriptor | undefined): string {
  return (field?.ty ?? "number").toLowerCase();
}

export function valueKind(field: FieldDescriptor | undefined): ValueKind {
  const ty = fieldType(field);
  if (ty === "bool") return "bool";
  if (ty === "enum") return "enum";
  if (ty === "string") return "string";
  if (isRatioField(field)) return "ratio";
  if (isIntegerField(field)) return "integer";
  return "float";
}

export function isRatioField(field: FieldDescriptor | undefined): boolean {
  if (!field) return false;
  if ((field.unit ?? "").toLowerCase() === "ratio") return true;
  return /0\.0\s*[–-]\s*1\.0/.test(field.description);
}

export function isHeadingField(field: FieldDescriptor | undefined): boolean {
  if (!field) return false;
  const unit = (field.unit ?? "").toLowerCase();
  return unit === "deg" && /heading|0\s*[–-]\s*360/i.test(field.description);
}

export function isIntegerField(field: FieldDescriptor | undefined): boolean {
  if (!field || fieldType(field) !== "number") return false;
  if (isRatioField(field)) return false;
  const unit = (field.unit ?? "").toLowerCase();
  if (INTEGER_UNITS.has(unit)) return true;
  return /sequence number/i.test(field.description) || field.path.endsWith(".sequence");
}

/** Relational compare ops only work on numbers in the workflow engine. */
export function operatorsForField(field: FieldDescriptor | undefined): CmpOp[] {
  switch (valueKind(field)) {
    case "bool":
    case "enum":
    case "string":
      return ["eq", "neq"];
    default:
      return [...ALL_CMP_OPS];
  }
}

export function enumOptions(field: FieldDescriptor | undefined): readonly string[] {
  if (!field) return [];
  const byPath = ENUM_BY_PATH[field.path];
  if (byPath) return byPath;
  const d = field.description;
  if (d.includes("GameState")) return ENUM_BY_PATH["game.state"];
  if (d.includes("VehicleType")) return ENUM_BY_PATH["vehicle.state.type"];
  if (d.includes("VehicleComponentDeploymentState")) return ENUM_BY_PATH["vehicle.state.flight.state.gear"];
  if (d.includes("VehicleMasterMode")) return ENUM_BY_PATH["vehicle.state.master_mode.mode"];
  if (d.includes("QuantumTravelState")) return ENUM_BY_PATH["vehicle.state.quantum_travel.state"];
  if (d.includes("ActorLocomotionState")) return ENUM_BY_PATH["actor.state.locomotion"];
  if (d.includes("ActorCrewRole")) return ENUM_BY_PATH["actor.state.crew_role"];
  return [];
}

export function defaultValueForField(field: FieldDescriptor | undefined): unknown {
  switch (valueKind(field)) {
    case "ratio":
      return 0.1;
    case "bool":
      return true;
    case "enum": {
      const opts = enumOptions(field);
      return opts[0] ?? "";
    }
    case "string":
      return "";
    case "integer":
    case "float":
      return 0;
  }
}

export function displayValue(stored: unknown, field: FieldDescriptor | undefined): string {
  if (stored == null) return "";
  const kind = valueKind(field);
  if (kind === "bool") return stored === true || stored === "true" ? "true" : "false";
  const n = asFiniteNumber(stored);
  if (n == null) return String(stored);
  if (kind === "ratio") return formatTrimmed(n * 100);
  if (kind === "integer") return String(Math.trunc(n));
  return formatTrimmed(n);
}

/**
 * Parse a UI string into the JSON value stored on the compare node.
 * Ratio fields are shown as percent 0–100 and stored as 0.0–1.0.
 */
export function parseConditionValue(
  raw: string,
  field: FieldDescriptor | undefined,
): ParseResult {
  const kind = valueKind(field);
  if (kind === "bool") {
    const s = raw.trim().toLowerCase();
    if (s === "true") return { ok: true, value: true };
    if (s === "false") return { ok: true, value: false };
    return { ok: false, reason: "nan" };
  }
  if (kind === "enum" || kind === "string") {
    const trimmed = raw.trim();
    if (trimmed === "") return { ok: false, reason: "empty" };
    if (kind === "enum") {
      const opts = enumOptions(field);
      if (opts.length && !opts.includes(trimmed)) {
        if (invalidStringPunctuation(trimmed)) return { ok: false, reason: "punctuation" };
      }
    } else if (invalidStringPunctuation(trimmed)) {
      return { ok: false, reason: "punctuation" };
    }
    return { ok: true, value: trimmed };
  }

  const parsed = parseDecimal(raw, kind === "integer");
  if (!parsed.ok) return parsed;
  let n = parsed.value;
  if (kind === "ratio") {
    n = clamp(n, 0, 100) / 100;
  } else if (isHeadingField(field)) {
    n = clamp(n, 0, 360);
  } else if (kind === "integer") {
    n = Math.trunc(n);
  }
  return { ok: true, value: n };
}

export function parseDecimal(
  raw: string,
  integer: boolean,
): { ok: true; value: number } | { ok: false; reason: ParseFail } {
  const s = raw.trim();
  if (s === "" || /[.,]$/.test(s)) return { ok: false, reason: "empty" };
  if (hasThousandsSeparator(s)) return { ok: false, reason: "thousands" };
  if (integer && /[.,]/.test(s)) return { ok: false, reason: "integer" };

  let normalized = s;
  if (!integer && s.includes(",") && !s.includes(".")) {
    normalized = s.replace(",", ".");
  } else if (s.includes(",") && s.includes(".")) {
    return { ok: false, reason: "thousands" };
  }

  if (!/^[+-]?\d+(\.\d+)?$/.test(normalized)) return { ok: false, reason: "nan" };
  const n = Number(normalized);
  if (!Number.isFinite(n)) return { ok: false, reason: "nan" };
  return { ok: true, value: n };
}

function hasThousandsSeparator(raw: string): boolean {
  if (/[\d][\s\u00a0\u202f'][\d]/.test(raw)) return true;
  if (raw.includes("'") || raw.includes("_")) return true;
  const commas = (raw.match(/,/g) ?? []).length;
  const dots = (raw.match(/\./g) ?? []).length;
  if (commas > 1 || dots > 1) return true;
  if (commas >= 1 && dots >= 1) return true;
  // `10,000` / `1,234` grouping, but not `0,105` (leading zero + 3 fractional digits).
  if (/^[+-]?\d{1,3}(,\d{3})+$/.test(raw)) {
    const intPart = raw.replace(/^[+-]/, "").split(",")[0];
    if (intPart !== "0") return true;
  }
  return false;
}

function invalidStringPunctuation(s: string): boolean {
  if (/[<>"'\\;,]/.test(s)) return true;
  for (let i = 0; i < s.length; i++) {
    if (s.charCodeAt(i) < 32) return true;
  }
  return false;
}

function asFiniteNumber(v: unknown): number | null {
  if (typeof v === "number" && Number.isFinite(v)) return v;
  if (typeof v === "string" && v.trim() !== "") {
    const n = Number(v);
    if (Number.isFinite(n)) return n;
  }
  return null;
}

function formatTrimmed(n: number): string {
  if (Number.isInteger(n)) return String(n);
  return n.toFixed(6).replace(/\.?0+$/, "");
}

function clamp(n: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, n));
}

export function applyCompareFieldChange(
  field: string,
  currentOp: CmpOp,
  catalog: FieldDescriptor[],
): { field: string; op: CmpOp; value: unknown } {
  const desc = findField(catalog, field);
  const allowed = operatorsForField(desc);
  const op = allowed.includes(currentOp) ? currentOp : "eq";
  return { field, op, value: defaultValueForField(desc) };
}

export function catalogFieldPaths(
  catalog: FieldDescriptor[],
  fallback: readonly string[],
  current: string,
): string[] {
  const paths = catalog.length ? catalog.map((f) => f.path) : [...fallback];
  if (current && !paths.includes(current)) paths.unshift(current);
  return paths;
}
