import { describe, expect, it } from "vitest";
import { dict } from "@/i18n/dict";
import type { FieldDescriptor } from "./types";
import {
  ALL_CMP_OPS,
  applyCompareFieldChange,
  displayValue,
  enumOptions,
  operatorsForField,
  parseConditionValue,
  parseDecimal,
  valueKind,
} from "./conditionValue";

function field(partial: Partial<FieldDescriptor> & Pick<FieldDescriptor, "path">): FieldDescriptor {
  return {
    ty: "number",
    unit: null,
    description: "",
    simulated: true,
    ...partial,
  };
}

const hydrogen = field({
  path: "vehicle.state.flight.instruments.hydrogen_fuel",
  unit: "ratio",
  description: "Hydrogen fuel 0.0–1.0",
});

const altitude = field({
  path: "vehicle.state.flight.instruments.altitude",
  unit: "m",
  description: "Altitude above sea level (near a planet)",
});

const heading = field({
  path: "vehicle.state.flight.instruments.heading",
  unit: "deg",
  description: "Compass heading 0–360",
});

const sequence = field({
  path: "header.sequence",
  description: "Frame sequence number",
});

const landed = field({
  path: "vehicle.state.flight.state.is_landed",
  ty: "bool",
  description: "Vehicle resting on a surface",
});

const gameState = field({
  path: "game.state",
  ty: "enum",
  description: "Official GameState enum name",
});

const gameMode = field({
  path: "game.game_mode",
  ty: "string",
  description: "Active game mode id (e.g. SC_Default)",
});

describe("operator labels", () => {
  it("uses written English labels, never raw tokens", () => {
    expect(dict.en.wf.ops).toEqual({
      eq: "equal to",
      neq: "not equal",
      lt: "less than",
      lte: "less or equal",
      gt: "greater than",
      gte: "greater or equal",
    });
    for (const op of ALL_CMP_OPS) {
      expect(dict.en.wf.ops[op]).not.toBe(op);
    }
  });

  it("uses written French labels, never raw tokens", () => {
    expect(dict.fr.wf.ops).toEqual({
      eq: "égal",
      neq: "différent",
      lt: "inférieur à",
      lte: "inférieur ou égal",
      gt: "supérieur à",
      gte: "supérieur ou égal",
    });
    for (const op of ALL_CMP_OPS) {
      expect(dict.fr.wf.ops[op]).not.toBe(op);
    }
  });
});

describe("operatorsForField", () => {
  it("keeps relational ops on numeric telemetry", () => {
    expect(operatorsForField(hydrogen)).toEqual([...ALL_CMP_OPS]);
    expect(operatorsForField(altitude)).toEqual([...ALL_CMP_OPS]);
  });

  it("filters lt/gt on bool, string, and enum (engine only compares numbers)", () => {
    expect(operatorsForField(landed)).toEqual(["eq", "neq"]);
    expect(operatorsForField(gameMode)).toEqual(["eq", "neq"]);
    expect(operatorsForField(gameState)).toEqual(["eq", "neq"]);
  });
});

describe("percent conversion (unit ratio)", () => {
  it("stores 0.0–1.0 when the user types percent 0–100", () => {
    expect(parseConditionValue("10", hydrogen)).toEqual({ ok: true, value: 0.1 });
    expect(parseConditionValue("0", hydrogen)).toEqual({ ok: true, value: 0 });
    expect(parseConditionValue("100", hydrogen)).toEqual({ ok: true, value: 1 });
  });

  it("displays stored 0.0–1.0 as percent", () => {
    expect(displayValue(0.1, hydrogen)).toBe("10");
    expect(displayValue(0, hydrogen)).toBe("0");
    expect(displayValue(1, hydrogen)).toBe("100");
    expect(displayValue(0.105, hydrogen)).toBe("10.5");
  });

  it("accepts French decimal comma on percent, then normalizes", () => {
    expect(parseConditionValue("10,5", hydrogen)).toEqual({ ok: true, value: 0.105 });
  });

  it("clamps percent to 0–100", () => {
    expect(parseConditionValue("150", hydrogen)).toEqual({ ok: true, value: 1 });
    expect(parseConditionValue("-5", hydrogen)).toEqual({ ok: true, value: 0 });
  });

  it("does not treat altitude as percent", () => {
    expect(parseConditionValue("10000", altitude)).toEqual({ ok: true, value: 10000 });
    expect(displayValue(10000, altitude)).toBe("10000");
  });
});

describe("numeric input rules", () => {
  it("rejects thousands separators", () => {
    expect(parseDecimal("10 000", false)).toEqual({ ok: false, reason: "thousands" });
    expect(parseDecimal("10,000", false)).toEqual({ ok: false, reason: "thousands" });
    expect(parseDecimal("10.000,5", false)).toEqual({ ok: false, reason: "thousands" });
    expect(parseConditionValue("10 000", altitude).ok).toBe(false);
  });

  it("accepts '.' as decimal on floats and French ',' then normalizes", () => {
    expect(parseConditionValue("12.5", altitude)).toEqual({ ok: true, value: 12.5 });
    expect(parseConditionValue("12,5", altitude)).toEqual({ ok: true, value: 12.5 });
    expect(parseConditionValue("12,", altitude)).toEqual({ ok: false, reason: "empty" });
    expect(parseConditionValue("12.", altitude)).toEqual({ ok: false, reason: "empty" });
  });

  it("rejects comma and extra decimals on integers", () => {
    expect(valueKind(sequence)).toBe("integer");
    expect(parseConditionValue("12,5", sequence)).toEqual({ ok: false, reason: "integer" });
    expect(parseConditionValue("12.5", sequence)).toEqual({ ok: false, reason: "integer" });
    expect(parseConditionValue("42", sequence)).toEqual({ ok: true, value: 42 });
  });

  it("clamps heading to 0–360", () => {
    expect(parseConditionValue("400", heading)).toEqual({ ok: true, value: 360 });
    expect(parseConditionValue("-10", heading)).toEqual({ ok: true, value: 0 });
    expect(parseConditionValue("180,5", heading)).toEqual({ ok: true, value: 180.5 });
  });
});

describe("bool and enum", () => {
  it("parses bool as true/false, not free text", () => {
    expect(parseConditionValue("true", landed)).toEqual({ ok: true, value: true });
    expect(parseConditionValue("false", landed)).toEqual({ ok: true, value: false });
    expect(parseConditionValue("yes", landed).ok).toBe(false);
  });

  it("exposes official GameState enum names", () => {
    expect(enumOptions(gameState)).toContain("GAME_STATE_IN_GAME");
    expect(enumOptions(gameState)).toContain("GAME_STATE_FRONT_END");
  });

  it("rejects invalid string punctuation", () => {
    expect(parseConditionValue("SC_Default", gameMode)).toEqual({ ok: true, value: "SC_Default" });
    expect(parseConditionValue('foo"bar', gameMode)).toEqual({ ok: false, reason: "punctuation" });
  });
});

describe("applyCompareFieldChange", () => {
  it("resets relational ops when switching to bool", () => {
    const next = applyCompareFieldChange("vehicle.state.flight.state.is_landed", "lt", [landed]);
    expect(next.op).toBe("eq");
    expect(next.value).toBe(true);
  });

  it("keeps lt on a numeric field and stores ratio as 0.0–1.0", () => {
    const next = applyCompareFieldChange("vehicle.state.flight.instruments.hydrogen_fuel", "lt", [
      hydrogen,
    ]);
    expect(next.op).toBe("lt");
    expect(next.value).toBe(0.1);
  });
});
