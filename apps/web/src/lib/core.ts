/**
 * Origin of the local StarCore HTTP + WebSocket core.
 *
 * Empty string = same origin (Vite proxy in the browser, or axum serving the UI).
 * Packaged Tauri loads `http://127.0.0.1:8787` as the window's initial URL
 * (no `navigate` / `set-webview-url`). `tauri dev` keeps Vite on :5173 for HMR
 * and talks to the in-process core on :8787 explicitly.
 *
 * Never use `https://` against the core: Tauri 2's Windows custom protocol is
 * `https://tauri.localhost`, and mixed-content fetch to `http://127.0.0.1:8787`
 * is blocked by WebView2.
 */
export function coreOrigin(): string {
  if (typeof window === "undefined") return "";
  const { protocol, hostname, port } = window.location;
  const loopback = hostname === "127.0.0.1" || hostname === "localhost";
  if (loopback && (port === "8787" || port === "")) {
    return "";
  }
  const w = window as Window & { __TAURI_INTERNALS__?: unknown; __TAURI__?: unknown };
  const tauriWebview =
    Boolean(w.__TAURI_INTERNALS__ || w.__TAURI__) ||
    hostname === "tauri.localhost" ||
    hostname === "asset.localhost" ||
    protocol === "tauri:";
  if (tauriWebview) {
    return "http://127.0.0.1:8787";
  }
  return "";
}

export function apiUrl(path: string): string {
  const origin = coreOrigin();
  const p = path.startsWith("/") ? path : `/${path}`;
  return origin ? `${origin}${p}` : p;
}

export function wsUrl(): string {
  const origin = coreOrigin();
  if (origin) {
    return `${origin.replace(/^http/, "ws")}/ws`;
  }
  const proto = location.protocol === "https:" ? "wss" : "ws";
  return `${proto}://${location.host}/ws`;
}
