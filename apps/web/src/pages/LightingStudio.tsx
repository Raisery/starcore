import { useEffect, useMemo, useState } from "react";
import { RgbPreview, zoneLabel } from "@/components/RgbPreview";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import { useApp } from "@/store/useApp";

export function LightingStudio() {
  const t = useT();
  const lighting = useApp((s) => s.lighting);
  const bridges = useApp((s) => s.lightingBridges);
  const refreshLighting = useApp((s) => s.refreshLighting);
  const implemented = lighting.filter((d) => d.implemented);
  const stubs = lighting.filter((d) => !d.implemented);
  const [deviceId, setDeviceId] = useState("keyboard");
  const [zone, setZone] = useState("grip");
  const [color, setColor] = useState("#ff0000");
  const [effect, setEffect] = useState("static");
  const [rawLog, setRawLog] = useState("");
  const [openRgbHost, setOpenRgbHost] = useState("127.0.0.1:6742");
  const [wledHosts, setWledHosts] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState("");

  useEffect(() => {
    void api.settings().then((s) => {
      setOpenRgbHost(String(s.openRgbHost ?? "127.0.0.1:6742"));
      const hosts = s.wledHosts;
      if (Array.isArray(hosts)) setWledHosts(hosts.map(String).join("\n"));
      else if (typeof hosts === "string") setWledHosts(hosts);
    });
  }, []);

  useEffect(() => {
    const virpil = implemented.find((d) => d.adapter === "virpil");
    if (virpil && (deviceId === "keyboard" || !implemented.some((d) => d.id === deviceId))) {
      setDeviceId(virpil.id);
      return;
    }
    if (!implemented.some((d) => d.id === deviceId) && implemented[0]) {
      setDeviceId(implemented[0].id);
    }
  }, [implemented, deviceId]);

  const selected = implemented.find((d) => d.id === deviceId);
  const zones = useMemo(() => (selected ? selected.zones.map(zoneLabel) : []), [selected]);

  const saveAndDiscover = async () => {
    setBusy(true);
    setMsg("");
    try {
      const hosts = wledHosts
        .split(/[\n,;]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      await api.saveSettings({ openRgbHost, openRgbEnabled: true, wledHosts: hosts, wledEnabled: true });
      await api.discoverLighting();
      await refreshLighting();
      setMsg(t.light.discovered);
    } catch (e) {
      setMsg(e instanceof Error ? e.message : t.stub);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-6">
      <h1 className="font-display text-4xl">{t.light.title}</h1>
      <p className="text-sm text-white/60 max-w-3xl">{t.light.hint}</p>

      <div className="panel p-4 grid md:grid-cols-2 gap-4">
        <label className="text-xs space-y-1">
          <span className="block text-white/50">{t.light.openRgbHost}</span>
          <input
            className="w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={openRgbHost}
            onChange={(e) => setOpenRgbHost(e.target.value)}
            placeholder="127.0.0.1:6742"
          />
          <span className="block text-white/35">{t.light.openRgbHelp}</span>
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">{t.light.wledHosts}</span>
          <textarea
            className="w-full h-20 bg-night-900 border border-cyan-400/20 rounded px-2 py-2 font-mono"
            value={wledHosts}
            onChange={(e) => setWledHosts(e.target.value)}
            placeholder={"192.168.1.50\nhttp://10.0.0.20"}
          />
          <span className="block text-white/35">{t.light.wledHelp}</span>
        </label>
        <div className="md:col-span-2 flex gap-2 items-center">
          <Button disabled={busy} onClick={() => void saveAndDiscover()}>
            {t.light.discover}
          </Button>
          {msg && <span className="text-xs text-orange-200">{msg}</span>}
        </div>
        {bridges.length > 0 && (
          <ul className="md:col-span-2 space-y-1 text-sm">
            {bridges.map((b) => (
              <li key={b.id} className="flex justify-between gap-3">
                <span>
                  {b.name}
                  {b.host ? <span className="text-white/40"> · {b.host}</span> : null}
                </span>
                <Badge tone={b.connected ? "green" : b.implemented ? "orange" : "muted"}>
                  {b.connected ? t.connected : b.implemented ? t.disconnected : t.stub}
                </Badge>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="panel p-4 flex flex-wrap gap-3 items-end">
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Device</span>
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={deviceId}
            onChange={(e) => {
              setDeviceId(e.target.value);
              setZone("");
            }}
          >
            {implemented.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name} ({d.adapter ?? "virtual"})
              </option>
            ))}
          </select>
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">{t.light.zone}</span>
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={zone}
            onChange={(e) => setZone(e.target.value)}
          >
            <option value="">{t.light.allZones}</option>
            {zones.map((z) => (
              <option key={z.id} value={z.id}>
                {z.name}
              </option>
            ))}
          </select>
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Color</span>
          <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
        </label>
        <label className="text-xs space-y-1">
          <span className="block text-white/50">Effect</span>
          <select
            className="bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
            value={effect}
            onChange={(e) => setEffect(e.target.value)}
          >
            <option value="static">static</option>
            <option value="pulse">pulse</option>
            <option value="blink">blink</option>
            <option value="gradient">gradient</option>
          </select>
        </label>
        <Button
          onClick={() =>
            void api.previewLighting({
              deviceId,
              zone: zone || undefined,
              color,
              effect,
            })
          }
        >
          {t.light.preview}
        </Button>
        <Button
          variant="ghost"
          onClick={() =>
            void (async () => {
              setBusy(true);
              setMsg("");
              try {
                const out = await api.virpilRaw({
                  deviceId: deviceId.startsWith("virpil:") ? deviceId : undefined,
                });
                const line = [
                  out.ok ? "OK" : "FAIL",
                  out.deviceId,
                  `${out.bytes ?? 0} bytes`,
                  out.path || "(no MI_01 path)",
                  out.hex,
                  out.matchesPythonRed ? "= Python FF,00,00" : `Python red: ${out.pythonRedHex ?? ""}`,
                  out.error ?? "",
                ]
                  .filter(Boolean)
                  .join("\n");
                setRawLog(line);
                setMsg(out.ok ? t.light.rawSent : (out.error ?? t.light.rawFailed));
                await refreshLighting();
              } catch (e) {
                setMsg(e instanceof Error ? e.message : t.stub);
              } finally {
                setBusy(false);
              }
            })()
          }
        >
          {t.light.sendRaw}
        </Button>
        <Button variant="ghost" onClick={() => void api.resetLighting()}>
          {t.light.reset}
        </Button>
      </div>
      {selected?.adapter === "virtual" && implemented.some((d) => d.adapter === "virpil") && (
        <p className="text-xs text-orange-200">
          {t.light.virtualSelected}
        </p>
      )}
      {rawLog && (
        <pre className="panel p-3 text-[11px] font-mono whitespace-pre-wrap break-all text-cyan-100/90">{rawLog}</pre>
      )}
      {(selected?.hidPaths ?? selected?.hid_paths ?? []).length > 0 && (
        <p className="text-[11px] font-mono text-white/40 break-all">
          HID: {(selected?.hidPaths ?? selected?.hid_paths ?? []).join(" | ")}
        </p>
      )}
      <div>
        <div className="hud-label mb-3">{t.light.virtual}</div>
        <RgbPreview devices={implemented.filter((d) => (d.adapter ?? "virtual") === "virtual")} />
      </div>
      {implemented.some((d) => d.adapter && d.adapter !== "virtual") && (
        <div>
          <div className="hud-label mb-3">{t.light.hardware}</div>
          <RgbPreview devices={implemented.filter((d) => d.adapter && d.adapter !== "virtual")} />
        </div>
      )}
      <div className="panel p-4">
        <div className="hud-label mb-3">{t.light.stubs}</div>
        <ul className="space-y-2 text-sm">
          {stubs.map((d) => (
            <li key={d.id} className="flex justify-between gap-3">
              <span>{d.name}</span>
              <Badge tone="muted">{d.stub_reason ?? d.stubReason ?? t.stub}</Badge>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
