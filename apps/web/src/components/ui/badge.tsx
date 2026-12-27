import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export function Badge({
  children,
  tone = "cyan",
  className,
}: {
  children: ReactNode;
  tone?: "cyan" | "green" | "red" | "orange" | "muted";
  className?: string;
}) {
  const tones = {
    cyan: "border-cyan-400/40 text-cyan-200 bg-cyan-400/10",
    green: "border-emerald-400/40 text-emerald-200 bg-emerald-400/10",
    red: "border-red-400/40 text-red-200 bg-red-500/10",
    orange: "border-orange-400/40 text-orange-200 bg-orange-500/10",
    muted: "border-white/15 text-white/60 bg-white/5",
  };
  return (
    <span className={cn("rounded border px-1.5 py-0.5 text-[10px] font-display uppercase tracking-wider", tones[tone], className)}>
      {children}
    </span>
  );
}
