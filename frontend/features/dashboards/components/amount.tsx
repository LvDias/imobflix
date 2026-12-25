import { Money } from "@/components/shared/money-text";
import type { Unit } from "../texts";

export function Amount({ value, unit }: { value: number | null | undefined; unit: Unit }) {
  if (value === null || value === undefined) return <>Ainda sem valor</>;
  return unit === "cents" ? <Money cents={value} /> : <span className="tabular-nums">{value.toLocaleString("pt-BR")}</span>;
}
