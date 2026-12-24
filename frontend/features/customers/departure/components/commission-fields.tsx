"use client";

import { Controller, useFormContext, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Input } from "@/components/ui/input";
import type { CommissionValues } from "../schemas/settlement";

const kinds = [
  { value: "amount", label: "Valor" },
  { value: "percentage", label: "Porcentagem dos honorários" },
];

export function CommissionFields({ legend }: { legend: string }) {
  const { control, formState, register } = useFormContext<CommissionValues>();
  const { errors } = formState;
  const kind = useWatch({ control, name: "kind" });
  return (
    <>
      <Controller
        control={control}
        name="kind"
        render={({ field: { onChange, ...field } }) => (
          <RadioField {...field} legend={legend} options={kinds} onValueChange={onChange} error={errors.kind?.message} />
        )}
      />
      {kind === "amount" && (
        <FormField label="Valor em reais" error={errors.amount?.message}>
          {(field) => <MoneyField {...field} {...register("amount")} />}
        </FormField>
      )}
      {kind === "percentage" && (
        <FormField label="Porcentagem" error={errors.percentage?.message}>
          {(field) => (
            <Input {...field} {...register("percentage")} inputMode="decimal" autoComplete="off" className="tabular-nums" />
          )}
        </FormField>
      )}
    </>
  );
}
