"use client";

import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { formatInput } from "./format-input";

export function formatPhone(value: string) {
  let digits = value.replace(/\D/g, "");
  if (digits.startsWith("55") && (value.trim().startsWith("+") || digits.length === 13)) digits = digits.slice(2);
  digits = digits.replace(/^0+/, "").slice(0, 11);
  if (digits.length < 3) return digits && `(${digits}`;
  const number = digits.slice(2);
  const prefix = /^[2-5]/.test(number) ? 4 : 5;
  const rest = number.slice(prefix, prefix + 4);
  return `(${digits.slice(0, 2)}) ${number.slice(0, prefix)}${rest && `-${rest}`}`;
}

export function PhoneField({ className, onChange, ...props }: Omit<React.ComponentProps<"input">, "type">) {
  return (
    <div className="relative">
      <span className="pointer-events-none absolute inset-y-0 left-3 flex items-center text-base text-muted-foreground md:text-sm">
        +55
      </span>
      <Input
        autoComplete="tel-national"
        {...props}
        type="tel"
        inputMode="tel"
        className={cn("pl-12 tabular-nums large-text:pl-20", className)}
        onChange={(event) => {
          formatInput(event.currentTarget, formatPhone);
          onChange?.(event);
        }}
      />
    </div>
  );
}
