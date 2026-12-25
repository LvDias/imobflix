"use client";

import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { formatMoney, parseMoney } from "./money";

export function MoneyField({
  className,
  onBlur,
  onChange,
  ...props
}: Omit<React.ComponentProps<"input">, "type" | "inputMode">) {
  return (
    <div className="relative">
      <span
        aria-hidden
        className="pointer-events-none absolute inset-y-0 left-3 flex items-center text-base text-muted-foreground md:text-sm"
      >
        R$
      </span>
      <Input
        autoComplete="off"
        {...props}
        type="text"
        inputMode="decimal"
        className={cn("pl-10 tabular-nums large-text:pl-16", className)}
        onChange={onChange}
        onBlur={(event) => {
          const input = event.currentTarget;
          const cents = parseMoney(input.value);
          const formatted = cents === undefined ? input.value : formatMoney(cents);
          if (formatted !== input.value) {
            input.value = formatted;
            onChange?.(event);
          }
          onBlur?.(event);
        }}
      />
    </div>
  );
}
