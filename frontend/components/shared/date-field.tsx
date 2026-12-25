"use client";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { businessDate } from "./business-date";
import { FormField } from "./form-field";

type FieldTexts = { label: string; help?: string; error?: string };
type NativeInput = Omit<React.ComponentProps<"input">, "type" | "className">;

const shortcutDays = [
  { label: "Hoje", days: 0 },
  { label: "Amanhã", days: 1 },
  { label: "Em 7 dias", days: 7 },
];

const typedDate = (input: HTMLInputElement) => (input.validity.badInput ? "incomplete" : input.value);

export function DateField({
  label,
  help,
  error,
  shortcuts = false,
  time,
  value,
  onChange,
  onBlur,
  ...props
}: FieldTexts &
  Omit<NativeInput, "value" | "onChange"> & {
    shortcuts?: boolean;
    time?: FieldTexts & NativeInput;
    value: string;
    onChange: (date: string) => void;
  }) {
  const readTyped = ({ currentTarget }: { currentTarget: HTMLInputElement }) => {
    const typed = typedDate(currentTarget);
    if (typed !== value) onChange(typed);
  };
  const date = (
    <FormField label={label} help={help} error={error}>
      {(control) => (
        <Input
          {...props}
          {...control}
          type="date"
          className="tabular-nums"
          value={value === "incomplete" ? "" : value}
          onChange={(event) => onChange(typedDate(event.currentTarget))}
          onKeyUp={readTyped}
          onBlur={(event) => {
            readTyped(event);
            onBlur?.(event);
          }}
        />
      )}
    </FormField>
  );
  return (
    <div className="space-y-2">
      {time ? (
        <div className="grid grid-cols-2 items-start gap-3 large-text:grid-cols-1">
          {date}
          <TimeInput {...time} />
        </div>
      ) : (
        date
      )}
      {shortcuts && (
        <div role="group" aria-label={`Atalhos: ${label}`} className="flex flex-wrap gap-2">
          {shortcutDays.map(({ label: shortcut, days }) => (
            <Button
              key={days}
              variant="outline"
              type="button"
              className="h-11 md:h-9"
              aria-pressed={value === businessDate(days)}
              onClick={() => onChange(businessDate(days))}
            >
              {shortcut}
            </Button>
          ))}
        </div>
      )}
    </div>
  );
}

function TimeInput({ label, help, error, ...props }: FieldTexts & NativeInput) {
  return (
    <FormField label={label} help={help} error={error}>
      {(control) => <Input {...props} {...control} type="time" className="tabular-nums" />}
    </FormField>
  );
}
