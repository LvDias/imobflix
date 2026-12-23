import type { FieldPath, FieldValues, UseFormReturn } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";

export function TextField<Values extends FieldValues, Output>({
  form,
  name,
  label,
  help,
  numeric,
}: {
  form: UseFormReturn<Values, unknown, Output>;
  name: FieldPath<Values>;
  label: string;
  help?: string;
  numeric?: boolean;
}) {
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} help={help} error={error?.message}>
      {(control) => (
        <Input {...control} {...form.register(name)} autoComplete="off" inputMode={numeric ? "numeric" : undefined} />
      )}
    </FormField>
  );
}
