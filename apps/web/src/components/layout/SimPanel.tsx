import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import { getPath, pct } from "@/lib/utils";
import { useApp } from "@/store/useApp";

const FUEL = "vehicle.state.flight.instruments.hydrogen_fuel";
const QFUEL = "vehicle.state.flight.instruments.quantum_fuel";
const ALT = "vehicle.state.flight.instruments.altitude";
const SPD = "vehicle.state.flight.instruments.speed";
const SH = "vehicle.state.shields.level";
const OXY = "actor.vitals.oxygen.current";
const GEAR = "vehicle.state.flight.state.gear";
const COUPLED = "vehicle.state.flight.settings.ifcs_coupled.active";
const FACE0 = "vehicle.state.shields.faces.0";
const FACE1 = "vehicle.state.shields.faces.1";
const FACE2 = "vehicle.state.shields.faces.2";
const FACE3 = "vehicle.state.shields.faces.3";
const PWR = "vehicle.state.power.powerplants";
const ENG = "vehicle.state.power.engines";
const WPN = "vehicle.state.power.weapons";

export function SimPanel() {
  const t = useT();
  const telemetry = useApp((s) => s.telemetry);
  const patchSim = useApp((s) => s.patchSim);
  if (!telemetry?.meta.simulated) return null;

  const num = (path: string, fallback = 0) => {
    const v = getPath(telemetry, path);
    return typeof v === "number" ? v : fallback;
  };

  return (
    <aside className="panel p-4 space-y-3">
      <div className="flex items-center justify-between">
        <div>
          <div className="hud-label">{t.sim.title}</div>
          <p className="text-xs text-white/50 mt-1">{t.sim.hint}</p>
        </div>
        <button
          className="text-xs text-cyan-300 hover:underline"
          onClick={() => void patchSim({ [FUEL]: 0.08, [ALT]: 12000 })}
        >
          Demo trip
        </button>
      </div>
      <Slider
        label={`${t.sim.fuel} ${pct(num(FUEL))}`}
        min={0}
        max={1}
        step={0.01}
        value={num(FUEL)}
        onChange={(v) => void patchSim({ [FUEL]: v })}
      />
      <Slider
        label={`${t.sim.qfuel} ${pct(num(QFUEL))}`}
        min={0}
        max={1}
        step={0.01}
        value={num(QFUEL)}
        onChange={(v) => void patchSim({ [QFUEL]: v })}
      />
      <Slider
        label={`${t.sim.alt} ${Math.round(num(ALT))} m`}
        min={0}
        max={20000}
        step={50}
        value={num(ALT)}
        onChange={(v) => void patchSim({ [ALT]: v })}
      />
      <Slider
        label={`${t.sim.speed} ${Math.round(num(SPD))} m/s`}
        min={0}
        max={400}
        step={1}
        value={num(SPD)}
        onChange={(v) => void patchSim({ [SPD]: v })}
      />
      <Slider
        label={`${t.sim.shields} ${pct(num(SH))}`}
        min={0}
        max={1}
        step={0.01}
        value={num(SH)}
        onChange={(v) =>
          void patchSim({
            [SH]: v,
            [FACE0]: v,
            [FACE1]: v,
            [FACE2]: v,
            [FACE3]: v,
          })
        }
      />
      <Slider
        label={`Shield front ${pct(num(FACE0, num(SH)))}`}
        min={0}
        max={1}
        step={0.01}
        value={num(FACE0, num(SH))}
        onChange={(v) => void patchSim({ [FACE0]: v })}
      />
      <Slider
        label={`${t.sim.oxygen} ${Math.round(num(OXY, 100))}`}
        min={0}
        max={100}
        step={1}
        value={num(OXY, 100)}
        onChange={(v) => void patchSim({ [OXY]: v })}
      />
      <label className="flex items-center justify-between text-sm">
        <span>{t.sim.gear}</span>
        <select
          className="bg-night-900 border border-cyan-400/20 rounded px-2 py-1 text-xs"
          value={String(getPath(telemetry, GEAR) ?? "")}
          onChange={(e) => void patchSim({ [GEAR]: e.target.value })}
        >
          <option value="VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED">Retracted</option>
          <option value="VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYING">Deploying</option>
          <option value="VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED">Deployed</option>
          <option value="VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTING">Retracting</option>
        </select>
      </label>
      <label className="flex items-center justify-between text-sm">
        <span>{t.sim.coupled}</span>
        <input
          type="checkbox"
          checked={Boolean(getPath(telemetry, COUPLED))}
          onChange={(e) => void patchSim({ [COUPLED]: e.target.checked })}
        />
      </label>
      <label className="flex items-center justify-between text-sm">
        <span>{t.sim.powerplants}</span>
        <input
          type="checkbox"
          checked={Boolean(getPath(telemetry, PWR))}
          onChange={(e) => void patchSim({ [PWR]: e.target.checked })}
        />
      </label>
      <label className="flex items-center justify-between text-sm">
        <span>{t.sim.engines}</span>
        <input
          type="checkbox"
          checked={Boolean(getPath(telemetry, ENG))}
          onChange={(e) => void patchSim({ [ENG]: e.target.checked })}
        />
      </label>
      <label className="flex items-center justify-between text-sm">
        <span>{t.sim.weaponsPwr}</span>
        <input
          type="checkbox"
          checked={Boolean(getPath(telemetry, WPN))}
          onChange={(e) => void patchSim({ [WPN]: e.target.checked })}
        />
      </label>
      <button
        className="text-xs text-white/40 hover:text-white"
        onClick={() => void api.resetLighting()}
      >
        Restore idle lighting
      </button>
    </aside>
  );
}

function Slider({
  label,
  min,
  max,
  step,
  value,
  onChange,
}: {
  label: string;
  min: number;
  max: number;
  step: number;
  value: number;
  onChange: (v: number) => void;
}) {
  return (
    <label className="block text-xs space-y-1">
      <span className="text-white/70">{label}</span>
      <input
        type="range"
        className="w-full"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
      />
    </label>
  );
}
