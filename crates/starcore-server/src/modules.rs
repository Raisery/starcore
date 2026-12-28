use starcore_core::modules::{Capability, ModuleInfo, ModuleKind, ModuleLifecycle, ModuleStatus};

pub struct StaticModule {
    info: ModuleInfo,
}

impl StaticModule {
    pub fn new(info: ModuleInfo) -> Self {
        Self { info }
    }
}

impl ModuleLifecycle for StaticModule {
    fn info(&self) -> ModuleInfo {
        self.info.clone()
    }
}

pub fn builtin_modules() -> Vec<StaticModule> {
    vec![
        StaticModule::new(ModuleInfo {
            id: "telemetry".into(),
            kind: ModuleKind::Telemetry,
            name: "Telemetry".into(),
            description: "Simulator and official GameTelemetryService adapters. One live connection.".into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![
                cap("telemetry.simulator", "adapter", true),
                cap("telemetry.official_sdk", "adapter", true),
            ],
        }),
        StaticModule::new(ModuleInfo {
            id: "workflows".into(),
            kind: ModuleKind::Workflows,
            name: "Workflows".into(),
            description: "Trigger / nested AND-OR conditions / actions engine.".into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![
                cap("workflow.engine", "runtime", true),
                cap("workflow.studio", "ui", true),
            ],
        }),
        StaticModule::new(ModuleInfo {
            id: "lighting".into(),
            kind: ModuleKind::Lighting,
            name: "Lighting".into(),
            description: "Virtual RGB plus OpenRGB SDK, WLED HTTP, and VIRPIL HID (VPC LED protocol). Priority restore, no duplicate frames."
                .into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![
                cap("rgb.virtual", "adapter", true),
                cap("rgb.openrgb", "adapter", true),
                cap("rgb.wled", "adapter", true),
                cap("rgb.virpil", "adapter", true),
                cap("rgb.windows_dynamic_lighting", "adapter", false),
            ],
        }),
        StaticModule::new(ModuleInfo {
            id: "cockpit".into(),
            kind: ModuleKind::Cockpit,
            name: "Cockpit Studio".into(),
            description: "Local dashboard over HTTP + WebSocket.".into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![cap("dashboard.remote", "server", true)],
        }),
        StaticModule::new(ModuleInfo {
            id: "persistence".into(),
            kind: ModuleKind::Persistence,
            name: "Persistence".into(),
            description: "SQLite config, workflows, dashboards, execution log.".into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![cap("store.sqlite", "storage", true)],
        }),
        StaticModule::new(ModuleInfo {
            id: "voice".into(),
            kind: ModuleKind::Voice,
            name: "Voice Assistant (JARVIS)".into(),
            description: "Not implemented. Local ASR/TTS is out of MVP scope.".into(),
            enabled: false,
            status: ModuleStatus::Stub,
            implemented: false,
            capabilities: vec![cap("voice.asr", "input", false), cap("voice.tts", "output", false)],
        }),
        StaticModule::new(ModuleInfo {
            id: "input".into(),
            kind: ModuleKind::Input,
            name: "Input Studio".into(),
            description: "Not implemented. HOTAS / HOSAS / keyboard capture is out of MVP scope.".into(),
            enabled: false,
            status: ModuleStatus::Stub,
            implemented: false,
            capabilities: vec![
                cap("input.hotas", "hardware", false),
                cap("input.keyboard", "hardware", false),
            ],
        }),
        StaticModule::new(ModuleInfo {
            id: "sdk".into(),
            kind: ModuleKind::Sdk,
            name: "Star Citizen SDK".into(),
            description:
                "GameTelemetryService on 127.0.0.1:2942 (Telemetry API 5.0.4). Game actions require player intent."
                    .into(),
            enabled: true,
            status: ModuleStatus::Running,
            implemented: true,
            capabilities: vec![
                cap("sdk.telemetry_stream", "grpc", true),
                cap("sdk.trigger_game_action", "grpc", true),
                cap("sdk.list_triggerable_actions", "grpc", true),
            ],
        }),
    ]
}

fn cap(id: &str, kind: &str, implemented: bool) -> Capability {
    Capability {
        id: id.into(),
        kind: kind.into(),
        implemented,
    }
}
