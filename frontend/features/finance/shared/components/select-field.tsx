import type { FieldPath, FieldValues, UseFormReturn } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";

export const optionsOf = (records: { id: string; name: string }[]) =>
  records.map(({ id, name }) => ({ value: id, label: name }));

export function SelectField<Values extends FieldValues, Output>({
  form,
  name,
  label,
  help,
  options = [],
  emptyLabel = "Escolha",
  onChange,
  children,
}: {
  form: UseFormReturn<Values, unknown, Output>;
  name: FieldPath<Values>;
  label: string;
  help?: React.ReactNode;
  options?: { value: string; label: string }[];
  emptyLabel?: string;
  onChange?: (value: string) => void;
  children?: React.ReactNode;
}) {
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} help={help} error={error?.message}>
      {(control) => (
        <NativeSelect
          {...control}
          {...form.register(name, { onChange: (event: { target: { value: string } }) => onChange?.(event.target.value) })}
        >
          {children ?? (
            <>
              <NativeSelectOption value="">{emptyLabel}</NativeSelectOption>
              {options.map((option) => (
                <NativeSelectOption key={option.value} value={option.value}>
                  {option.label}
                </NativeSelectOption>
              ))}
            </>
          )}
        </NativeSelect>
      )}
    </FormField>
  );
}
