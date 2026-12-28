# @starcore/web

React UI for StarCore. Run from the repository root — see the root [README](../../README.md).

Vite binds **`127.0.0.1:5173`** (not `localhost` / IPv6) so `pnpm desktop` matches Tauri `devUrl`.

**Desktop:** from the repo root run `pnpm desktop` only. Do not open `:5173` in Chrome while Tauri is starting.

**Browser-only:** start the core first, then Vite:

```bash
cargo run -p starcore-server
pnpm --filter @starcore/web dev
```

Then open [http://127.0.0.1:5173](http://127.0.0.1:5173).
