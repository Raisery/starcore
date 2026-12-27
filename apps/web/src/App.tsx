import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { Shell } from "@/components/layout/Shell";
import { CockpitStudio } from "@/pages/CockpitStudio";
import { Dashboard } from "@/pages/Dashboard";
import { LightingStudio } from "@/pages/LightingStudio";
import { Overview } from "@/pages/Overview";
import { DevicesPage, InputPage, ProfilesPage, SettingsPage, VoicePage } from "@/pages/StubPages";
import { TelemetryExplorer } from "@/pages/TelemetryExplorer";
import { Workflows } from "@/pages/Workflows";

export default function App() {
  return (
    <BrowserRouter>
      <Routes>
        <Route path="/dashboard" element={<Dashboard />} />
        <Route element={<Shell />}>
          <Route path="/" element={<Overview />} />
          <Route path="/workflows" element={<Workflows />} />
          <Route path="/workflows/:id" element={<Workflows />} />
          <Route path="/cockpit" element={<CockpitStudio />} />
          <Route path="/lighting" element={<LightingStudio />} />
          <Route path="/voice" element={<VoicePage />} />
          <Route path="/input" element={<InputPage />} />
          <Route path="/telemetry" element={<TelemetryExplorer />} />
          <Route path="/profiles" element={<ProfilesPage />} />
          <Route path="/devices" element={<DevicesPage />} />
          <Route path="/settings" element={<SettingsPage />} />
        </Route>
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </BrowserRouter>
  );
}
