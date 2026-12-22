"use client";

import { useId } from "react";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";

export function CheckboxList({
  options,
  value,
  onChange,
}: {
  options: { id: string; label: React.ReactNode }[];
  value: string[];
  onChange: (value: string[]) => void;
}) {
  const id = useId();
  return (
    <ul>
      {options.map((option) => (
        <li key={option.id} className="flex items-center gap-2">
          <Checkbox
            id={`${id}-${option.id}`}
            checked={value.includes(option.id)}
            onCheckedChange={(checked) =>
              onChange(checked === true ? [...value, option.id] : value.filter((other) => other !== option.id))
            }
          />
          <Label htmlFor={`${id}-${option.id}`} className="min-h-11 min-w-0 flex-1 font-normal wrap-anywhere">
            {option.label}
          </Label>
        </li>
      ))}
    </ul>
  );
}
