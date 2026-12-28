import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function getPath(obj: unknown, path: string): unknown {
  return path.split(".").reduce<unknown>((acc, key) => {
    if (acc && typeof acc === "object") {
      return (acc as Record<string, unknown>)[key];
    }
    return undefined;
  }, obj);
}

export function fmtNum(n: unknown, digits = 1): string {
  if (typeof n !== "number" || Number.isNaN(n)) return "—";
  return n.toLocaleString(undefined, { maximumFractionDigits: digits });
}

export function pct(n: unknown): string {
  if (typeof n !== "number") return "—";
  return `${Math.round(n * 100)}%`;
}

export function gearLabel(v: unknown): string {
  const s = String(v ?? "");
  if (s.includes("DEPLOYED") && !s.includes("DEPLOYING")) return "Deployed";
  if (s.includes("DEPLOYING")) return "Deploying";
  if (s.includes("RETRACTING")) return "Retracting";
  if (s.includes("RETRACTED")) return "Retracted";
  return s || "—";
}
