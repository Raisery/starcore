use starcore_core::modules::{Capability, ModuleInfo, ModuleKind, ModuleLifecycle, ModuleStatus};

use crate::action_schema;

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
        StaticModule::new(info(
            "telemetry",
            ModuleKind::Telemetry,
            "Telemetry",
            "Simulator and official GameTelemetryService adapters. One live connection.",
            true,
            ModuleStatus::Running,
            true,
            vec![
                cap("telemetry.simulator", "adapter", true),
                cap("telemetry.official_sdk", "adapter", true),
            ],
        )),
        StaticModule::new({
            let mut m = info(
                "workflows",
                ModuleKind::Workflows,
                "Workflows",
                "Trigger / nested AND-OR conditions / actions engine.",
                true,
                ModuleStatus::Running,
                true,
                vec![
                    cap("workflow.engine", "runtime", true),
                    cap("workflow.studio", "ui", true),
                ],
            );
            m.action_schemas = action_schema::workflow_actions();
            m.trigger_schemas = action_schema::trigger_schemas();
            m.condition_schemas = action_schema::condition_schemas();
            m
        }),
        StaticModule::new({
            let mut m = info(
                "lighting",
                ModuleKind::Lighting,
                "Lighting",
                "Virtual RGB plus OpenRGB SDK, WLED HTTP, and VIRPIL HID (VPC LED protocol). Priority restore, no duplicate frames.",
                true,
                ModuleStatus::Running,
                true,
                vec![
                    cap("rgb.virtual", "adapter", true),
                    cap("rgb.openrgb", "adapter", true),
                    cap("rgb.wled", "adapter", true),
                    cap("rgb.virpil", "adapter", true),
                    cap("rgb.windows_dynamic_lighting", "adapter", false),
                ],
            );
            m.action_schemas = action_schema::lighting_actions();
            m
        }),
        StaticModule::new(info(
            "cockpit",
            ModuleKind::Cockpit,
            "Cockpit Studio",
            "Local dashboard over HTTP + WebSocket.",
            true,
            ModuleStatus::Running,
            true,
            vec![cap("dashboard.remote", "server", true)],
        )),
        StaticModule::new(info(
            "persistence",
            ModuleKind::Persistence,
            "Persistence",
            "SQLite config, workflows, dashboards, execution log.",
            true,
            ModuleStatus::Running,
            true,
            vec![cap("store.sqlite", "storage", true)],
        )),
        StaticModule::new(info(
            "voice",
            ModuleKind::Voice,
            "Voice Assistant (JARVIS)",
            "Not implemented. Local ASR/TTS is out of MVP scope.",
            false,
            ModuleStatus::Stub,
            false,
            vec![cap("voice.asr", "input", false), cap("voice.tts", "output", false)],
        )),
        StaticModule::new(info(
            "input",
            ModuleKind::Input,
            "Input Studio",
            "Not implemented. HOTAS / HOSAS / keyboard capture is out of MVP scope.",
            false,
            ModuleStatus::Stub,
            false,
            vec![
                cap("input.hotas", "hardware", false),
                cap("input.keyboard", "hardware", false),
            ],
        )),
        StaticModule::new(info(
            "sdk",
            ModuleKind::Sdk,
            "Star Citizen SDK",
            "GameTelemetryService on 127.0.0.1:2942 (Telemetry API 5.0.4). Game actions require player intent.",
            true,
            ModuleStatus::Running,
            true,
            vec![
                cap("sdk.telemetry_stream", "grpc", true),
                cap("sdk.trigger_game_action", "grpc", true),
                cap("sdk.list_triggerable_actions", "grpc", true),
            ],
        )),
    ]
}

fn info(
    id: &str,
    kind: ModuleKind,
    name: &str,
    description: &str,
    enabled: bool,
    status: ModuleStatus,
    implemented: bool,
    capabilities: Vec<Capability>,
) -> ModuleInfo {
    ModuleInfo {
        id: id.into(),
        kind,
        name: name.into(),
        description: description.into(),
        enabled,
        status,
        implemented,
        capabilities,
        action_schemas: vec![],
        trigger_schemas: vec![],
        condition_schemas: vec![],
    }
}

fn cap(id: &str, kind: &str, implemented: bool) -> Capability {
    Capability {
        id: id.into(),
        kind: kind.into(),
        implemented,
    }
}
