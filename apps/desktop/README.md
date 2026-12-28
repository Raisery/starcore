# StarCore desktop shell (Tauri 2)

The MVP runtime in this repository is:

1. `starcore-server` (Rust / Axum / SQLite)
2. `apps/web` (React / Vite)

This folder is the **future Tauri 2 wrapper**. It is not built in the default workspace because this environment has no `webkit2gtk-4.1` (required to compile Tauri on Linux).

When webkit2gtk is available:

```bash
# from repo root, after the web UI is built
pnpm --filter @starcore/web build
cd apps/desktop
# then initialise Tauri 2 against ../web as the frontend
```

The desktop shell should only host the web UI and keep the core running in the background. It must not talk to Star Citizen itself.
