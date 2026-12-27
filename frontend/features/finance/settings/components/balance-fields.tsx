import { Controller, type UseFormReturn } from "react-hook-form";
import { businessDate, formatDay } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import type { BalanceInput, BalanceOutput } from "../schemas/account-balances";

const signOptions = [
  { value: "positive", label: "Positivo" },
  { value: "negative", label: "Negativo" },
];

export function BalanceFields({
  form,
  fixedDay,
}: {
  form: UseFormReturn<BalanceInput, unknown, BalanceOutput>;
  fixedDay?: string;
}) {
  const { errors } = form.formState;
  return (
    <>
      {fixedDay ? (
        <p className="text-sm">Dia: {formatDay(fixedDay)}</p>
      ) : (
        <Controller
          control={form.control}
          name="date"
          render={({ field }) => <DateField {...field} label="Dia" max={businessDate()} error={errors.date?.message} />}
        />
      )}
      <FormField label="Saldo no banco no fim do dia, em reais" error={errors.amount?.message}>
        {(control) => <MoneyField {...control} {...form.register("amount")} />}
      </FormField>
      <Controller
        control={form.control}
        name="sign"
        render={({ field: { onChange, ...props } }) => (
          <RadioField {...props} legend="O saldo está" options={signOptions} onValueChange={onChange} className="gap-0" />
        )}
      />
    </>
  );
}
