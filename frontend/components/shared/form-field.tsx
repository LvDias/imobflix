import { useId } from "react";
import { CircleAlert } from "lucide-react";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";

type Control = { id: string; "aria-invalid": boolean; "aria-describedby": string | undefined };

export function FormField({
  label,
  help,
  error,
  children,
}: {
  label: string;
  help?: React.ReactNode;
  error?: React.ReactNode;
  children: (control: Control) => React.ReactNode;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  const helpId = `${id}-help`;
  const describedBy = [error && errorId, help && helpId].filter(Boolean).join(" ");
  return (
    <Field className="gap-2">
      <FieldLabel htmlFor={id} className="wrap-anywhere">{label}</FieldLabel>
      {children({ id, "aria-invalid": Boolean(error), "aria-describedby": describedBy || undefined })}
      {error && (
        <FieldError id={errorId} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
      {help && <FieldDescription id={helpId}>{help}</FieldDescription>}
    </Field>
  );
}
