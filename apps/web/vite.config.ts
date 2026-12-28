import type { IncomingMessage, ServerResponse } from "node:http";
import path from "node:path";
import { defineConfig, type ProxyOptions } from "vite";
import react from "@vitejs/plugin-react";

const CORE = "http://127.0.0.1:8787";

/** Must match `build.devUrl` in apps/desktop/src-tauri/tauri.conf.json. */
const DEV_HOST = "127.0.0.1";
const DEV_PORT = 5173;

function coreProxy(ws = false): ProxyOptions {
  return {
    target: CORE,
    ws,
    changeOrigin: true,
    configure(proxy) {
      // During `pnpm desktop`, Vite is up before the in-process core binds :8787.
      // http-proxy throws if this error is unhandled, which kills Vite and makes
      // `tauri dev` wait 180s then exit ("Could not connect to 127.0.0.1:5173").
      proxy.on("error", (_err: Error, _req: IncomingMessage, res: ServerResponse) => {
        if (res && typeof res.writeHead === "function" && !res.headersSent) {
          res.writeHead(503, { "Content-Type": "application/json" });
          res.end(JSON.stringify({ error: "StarCore core is starting" }));
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [react()],
  // Keep rustc / tauri logs visible when this config is used from `pnpm desktop`.
  clearScreen: false,
  resolve: {
    alias: { "@": path.resolve(import.meta.dirname, "src") },
  },
  server: {
    // Windows resolves `localhost` to ::1 first. Tauri probes 127.0.0.1:5173.
    host: DEV_HOST,
    port: DEV_PORT,
    strictPort: true,
    open: false,
    hmr: { host: DEV_HOST, protocol: "ws" },
    watch: { ignored: ["**/src-tauri/**"] },
    proxy: {
      "/api": coreProxy(),
      "/ws": coreProxy(true),
    },
  },
});
