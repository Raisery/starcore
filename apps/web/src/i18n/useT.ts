import { dict } from "./dict";
import { useApp } from "@/store/useApp";

export function useT() {
  const locale = useApp((s) => s.locale);
  return dict[locale];
}
