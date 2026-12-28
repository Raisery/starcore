/**
 * Origin of the local StarCore HTTP + WebSocket core.
 *
 * Empty string = same origin (Vite proxy in the browser, or axum serving the UI).
 * Inside the Tauri webview the UI is not on :8787, so we talk to the in-process core explicitly.
 */
export function coreOrigin(): string {
  if (typeof window === "undefined") return "";
  const w = window as Window & { __TAURI_INTERNALS__?: unknown; __TAURI__?: unknown };
  if (w.__TAURI_INTERNALS__ || w.__TAURI__) {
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
