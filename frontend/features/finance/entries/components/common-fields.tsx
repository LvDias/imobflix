import { Controller, type Control, type FieldPath, type FieldValues, type UseFormReturn } from "react-hook-form";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Textarea } from "@/components/ui/textarea";
import type { EntryStatus } from "../api/entries";
import { statusOptions } from "../options";

export const inlineOptions = "flex flex-wrap gap-x-5 gap-y-0";

type Form<Values extends FieldValues, Output> = UseFormReturn<Values, unknown, Output>;

export function AmountField<Values extends FieldValues & { amount: string }, Output>({
  form,
  label = "Valor em reais",
}: {
  form: Form<Values, Output>;
  label?: string;
}) {
  const name = "amount" as FieldPath<Values>;
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label={label} error={error?.message}>
      {(control) => <MoneyField {...control} {...form.register(name)} className="text-lg md:text-lg" />}
    </FormField>
  );
}

export function EntryDateField<Values extends FieldValues & { date: string }, Output>({
  control,
  help,
}: {
  control: Control<Values, unknown, Output>;
  help?: string;
}) {
  return (
    <Controller
      control={control}
      name={"date" as FieldPath<Values>}
      render={({ field, fieldState }) => (
        <DateField {...field} label="Data" help={help} error={fieldState.error?.message} />
      )}
    />
  );
}

const statusHelp = "Efetivado: o dinheiro já entrou ou saiu. Aguardando: ainda não.";

export function StatusField({
  value,
  onChange,
  options = statusOptions,
  help = statusHelp,
  error,
}: {
  value: EntryStatus;
  onChange: (status: EntryStatus) => void;
  options?: typeof statusOptions;
  help?: string;
  error?: string;
}) {
  return (
    <div className="space-y-1">
      <RadioField
        legend="Situação"
        className={inlineOptions}
        value={value}
        onValueChange={(status) => onChange(status as EntryStatus)}
        options={options}
        error={error}
      />
      <p className="text-sm text-muted-foreground">{help}</p>
    </div>
  );
}

export function NoteField<Values extends FieldValues & { note: string }, Output>({ form }: { form: Form<Values, Output> }) {
  const name = "note" as FieldPath<Values>;
  const { error } = form.getFieldState(name, form.formState);
  return (
    <FormField label="Observação (opcional)" error={error?.message}>
      {(control) => <Textarea {...control} {...form.register(name)} />}
    </FormField>
  );
}
