import type { FieldPath, FieldValues, UseFormReturn } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";

export function RateField<Values extends FieldValues, Output>({
  form,
  name,
  label,
}: {
  form: UseFormReturn<Values, unknown, Output>;
  name: FieldPath<Values>;
  label: string;
}) {
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} error={error?.message}>
      {(control) => (
        <div className="relative">
          <Input
            {...control}
            {...form.register(name)}
            autoComplete="off"
            inputMode="decimal"
            className="pr-9 tabular-nums"
          />
          <span
            aria-hidden
            className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-base text-muted-foreground md:text-sm"
          >
            %
          </span>
        </div>
      )}
    </FormField>
  );
}
