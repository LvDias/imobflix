import { useId } from "react";
import { CircleAlert } from "lucide-react";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldError } from "@/components/ui/field";
import { Label } from "@/components/ui/label";

export function CheckboxRow({
  label,
  hint,
  error,
  ...props
}: React.ComponentProps<typeof Checkbox> & { label: string; hint?: string; error?: string }) {
  const id = useId();
  const describedBy = [error && `${id}-error`, hint && `${id}-hint`].filter(Boolean).join(" ");
  return (
    <div>
      <Label htmlFor={id} className="min-h-11 leading-snug font-normal wrap-anywhere">
        <Checkbox
          {...props}
          id={id}
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy || undefined}
        />
        {label}
      </Label>
      {hint && (
        <p id={`${id}-hint`} className="pl-7 text-sm text-muted-foreground">
          {hint}
        </p>
      )}
      {error && (
        <FieldError id={`${id}-error`} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
    </div>
  );
}
