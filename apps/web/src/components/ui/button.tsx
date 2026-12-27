import { cva, type VariantProps } from "class-variance-authority";
import type { ButtonHTMLAttributes } from "react";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 rounded-md font-display text-sm font-semibold tracking-wide transition disabled:opacity-40 disabled:pointer-events-none",
  {
    variants: {
      variant: {
        default: "bg-cyan-400/90 text-night-950 hover:bg-cyan-300 shadow-glow",
        ghost: "border border-cyan-400/20 bg-transparent text-cyan-100 hover:bg-cyan-400/10",
        danger: "bg-red-500/90 text-white hover:bg-red-400",
        warn: "bg-orange-500/90 text-night-950 hover:bg-orange-400",
      },
      size: {
        default: "h-9 px-3",
        sm: "h-8 px-2 text-xs",
        lg: "h-11 px-4",
      },
    },
    defaultVariants: { variant: "default", size: "default" },
  },
);

type Props = ButtonHTMLAttributes<HTMLButtonElement> & VariantProps<typeof buttonVariants>;

export function Button({ className, variant, size, ...props }: Props) {
  return <button className={cn(buttonVariants({ variant, size }), className)} {...props} />;
}
