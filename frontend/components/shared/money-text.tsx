import { cn } from "cn";
import { formatMoney } from "./money";

export type MoneySign = "+" | "−";

export function Money({ cents, sign, className }: { cents: number; sign?: MoneySign; className?: string }) {
  const shown = cents < 0 ? "−" : cents > 0 ? sign : undefined;
  return (
    <span className={cn("whitespace-nowrap tabular-nums large-text:whitespace-normal", cents < 0 && "text-destructive", className)}>
      {shown && (
        <>
          <span aria-hidden>{shown}</span>
          <span className="sr-only">{shown === "−" ? "menos " : "mais "}</span>
        </>
      )}
      R$ {formatMoney(Math.abs(cents))}
    </span>
  );
}
