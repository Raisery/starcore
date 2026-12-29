import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useT } from "@/i18n/useT";
import { api } from "@/lib/api";
import { useApp } from "@/store/useApp";
import { useEffect, useState } from "react";

export function VoicePage() {
  const t = useT();
  return (
    <Stub title={t.voice.title} body={t.voice.body} />
  );
}

export function InputPage() {
  const t = useT();
  return <Stub title={t.input.title} body={t.input.body} />;
}

function Stub({ title, body }: { title: string; body: string }) {
  const t = useT();
  return (
    <div className="space-y-4">
      <h1 className="font-display text-4xl">{title}</h1>
      <Badge tone="muted">{t.stub}</Badge>
      <p className="max-w-2xl text-white/70">{body}</p>
    </div>
  );
}

export function DevicesPage() {
  const t = useT();
  const lighting = useApp((s) => s.lighting);
  return (
    <div className="space-y-4">
      <h1 className="font-display text-4xl">{t.devices.title}</h1>
      <div className="grid md:grid-cols-2 gap-4">
        <div className="panel p-4">
          <div className="hud-label mb-2">{t.devices.rgb}</div>
          <ul className="space-y-2 text-sm">
            {lighting.map((d) => (
              <li key={d.id} className="flex justify-between">
                <span>{d.name}</span>
                <Badge tone={d.implemented ? "green" : "muted"}>
                  {d.implemented ? (d.adapter ?? "virtual") : t.stub}
                </Badge>
              </li>
            ))}
          </ul>
        </div>
        <div className="panel p-4 space-y-3">
          <div className="hud-label">{t.devices.input}</div>
          <p className="text-sm text-white/50">HOTAS / keyboard hardware capture is not implemented.</p>
          <div className="hud-label">{t.devices.voice}</div>
          <p className="text-sm text-white/50">JARVIS is not implemented.</p>
        </div>
      </div>
    </div>
  );
}

export function ProfilesPage() {
  const t = useT();
  const [raw, setRaw] = useState("");
  useEffect(() => {
    void api.profiles().then((p) => setRaw(JSON.stringify(p, null, 2)));
  }, []);
  return (
    <div className="space-y-4">
      <h1 className="font-display text-4xl">{t.profiles.title}</h1>
      <textarea
        className="w-full h-64 bg-night-900 border border-cyan-400/20 rounded p-3 font-mono text-xs"
        value={raw}
        onChange={(e) => setRaw(e.target.value)}
      />
      <Button
        onClick={() => {
          try {
            void api.saveProfiles(JSON.parse(raw));
          } catch {
            /* ignore */
          }
        }}
      >
        {t.profiles.save}
      </Button>
    </div>
  );
}

export function SettingsPage() {
  const t = useT();
  const locale = useApp((s) => s.locale);
  const setLocale = useApp((s) => s.setLocale);
  const telemetry = useApp((s) => s.telemetry);
  const [host, setHost] = useState("127.0.0.1:2942");
  const [pword, setPword] = useState("");
  const [adapter, setAdapter] = useState<"simulator" | "official_sdk">("simulator");
  const [msg, setMsg] = useState("");
  useEffect(() => {
    void api.settings().then((s) => {
      setHost(String(s.sdkHost ?? "127.0.0.1:2942"));
      setPword(String(s.pword ?? ""));
      setAdapter(s.adapter === "official_sdk" ? "official_sdk" : "simulator");
    });
  }, []);
  useEffect(() => {
    if (telemetry?.meta.source === "official_sdk") setAdapter("official_sdk");
    if (telemetry?.meta.source === "simulator") setAdapter("simulator");
  }, [telemetry?.meta.source]);

  const switchAdapter = async (kind: "simulator" | "official_sdk") => {
    setMsg(t.settings.connecting);
    try {
      const current = await api.settings();
      await api.saveSettings({ ...current, locale, adapter: kind, sdkHost: host, pword, theme: "night" });
      await api.setAdapter(kind);
      setAdapter(kind);
      setMsg("");
    } catch (e) {
      setMsg(e instanceof Error ? e.message : t.stub);
    }
  };

  return (
    <div className="space-y-6 max-w-xl">
      <h1 className="font-display text-4xl">{t.settings.title}</h1>
      <label className="block text-sm space-y-1">
        <span>{t.settings.locale}</span>
        <select
          className="w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
          value={locale}
          onChange={(e) => setLocale(e.target.value as "en" | "fr")}
        >
          <option value="en">English</option>
          <option value="fr">Français</option>
        </select>
      </label>
      <label className="block text-sm space-y-1">
        <span>{t.settings.adapter}</span>
        <div className="flex gap-2">
          <Button
            variant={adapter === "simulator" ? "default" : "ghost"}
            onClick={() => void switchAdapter("simulator")}
          >
            {t.settings.simulator}
          </Button>
          <Button
            variant={adapter === "official_sdk" ? "default" : "ghost"}
            onClick={() => void switchAdapter("official_sdk")}
          >
            {t.settings.sdk}
          </Button>
        </div>
        <span className="text-xs text-white/40">{telemetry?.meta.adapter_status}</span>
      </label>
      <label className="block text-sm space-y-1">
        <span>{t.settings.host}</span>
        <input
          className="w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
          value={host}
          onChange={(e) => setHost(e.target.value)}
        />
      </label>
      <label className="block text-sm space-y-1">
        <span>{t.settings.pword}</span>
        <input
          type="password"
          autoComplete="off"
          className="w-full bg-night-900 border border-cyan-400/20 rounded px-2 py-2"
          value={pword}
          onChange={(e) => setPword(e.target.value)}
        />
        <span className="text-xs text-white/40">{t.settings.pwordHint}</span>
      </label>
      <Button
        onClick={async () => {
          const current = await api.settings();
          await api.saveSettings({ ...current, locale, adapter, sdkHost: host, pword, theme: "night" });
          setMsg("saved");
        }}
      >
        {t.settings.save}
      </Button>
      {msg && <p className="text-sm text-orange-200">{msg}</p>}
    </div>
  );
}
