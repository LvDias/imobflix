"use client";

import { cn } from "cn";
import { Input } from "@/components/ui/input";
import { formatInput } from "./format-input";

const formatCode = (value: string) => value.replace(/\D/g, "").slice(0, 6);

export function CodeField({ className, onChange, ...props }: Omit<React.ComponentProps<"input">, "type">) {
  return (
    <Input
      {...props}
      type="text"
      data-not-kept
      inputMode="numeric"
      className={cn("text-lg tracking-widest tabular-nums md:h-11 md:text-lg", className)}
      onChange={(event) => {
        formatInput(event.currentTarget, formatCode);
        onChange?.(event);
      }}
    />
  );
}
