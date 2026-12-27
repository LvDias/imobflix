import { CircleAlert } from "lucide-react";
import { useId } from "react";
import { FieldError, FieldLegend, FieldSet } from "@/components/ui/field";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";

export function RadioField({
  legend,
  hidesLegend = false,
  help,
  options,
  error,
  ...props
}: React.ComponentProps<typeof RadioGroup> & {
  legend: string;
  // Only for who hears it: what is around already says it to who sees.
  hidesLegend?: boolean;
  help?: string;
  options: { value: string; label: string; description?: string; disabled?: boolean }[];
  error?: string;
}) {
  const id = useId();
  return (
    <FieldSet className="gap-2">
      <FieldLegend id={`${id}-legend`} variant="label" className={hidesLegend ? "sr-only" : "mb-1 wrap-anywhere"}>
        {legend}
      </FieldLegend>
      {help && (
        <p id={`${id}-help`} className="text-sm wrap-anywhere text-muted-foreground">
          {help}
        </p>
      )}
      <RadioGroup
        {...props}
        aria-labelledby={`${id}-legend`}
        aria-invalid={Boolean(error)}
        aria-describedby={[error && `${id}-error`, help && `${id}-help`].filter(Boolean).join(" ") || undefined}
      >
        {options.map(({ value, label, description, disabled }) => (
          <div key={value} className="flex gap-2">
            <RadioGroupItem
              id={`${id}-${value}`}
              value={value}
              disabled={disabled}
              aria-describedby={description && `${id}-${value}-description`}
              className="mt-3"
            />
            <Label htmlFor={`${id}-${value}`} className="min-h-11 min-w-0 flex-1 flex-col items-start gap-1 pt-3 leading-[1.25rem] font-normal wrap-anywhere">
              {label}
              {description && (
                <span id={`${id}-${value}-description`} className="leading-snug text-muted-foreground">
                  {description}
                </span>
              )}
            </Label>
          </div>
        ))}
      </RadioGroup>
      {error && (
        <FieldError id={`${id}-error`} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
    </FieldSet>
  );
}
