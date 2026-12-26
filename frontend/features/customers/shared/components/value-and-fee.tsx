"use client";

import { useId, useState } from "react";
import { useFormContext, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { calculatedFee, type FeeValues } from "../schemas/fee";

const reservedLine = <span aria-hidden>&nbsp;</span>;

export function ValueAndFee({
  label,
  withFee,
  first,
  valueHelp,
  feeHelp,
}: {
  label: string;
  withFee: boolean;
  first?: "value" | "fee";
  valueHelp?: string | false;
  feeHelp?: string;
}) {
  const id = useId();
  const { clearErrors, control, formState, getValues, register, setValue } = useFormContext<FeeValues>();
  const { errors } = formState;
  const [typed, amount, percentage] = useWatch({
    control,
    name: ["fee_typed", "fee_amount_cents", "fee_percentage"],
  });
  const [message, setMessage] = useState("");

  function calculate() {
    const values = getValues();
    const other = values.fee_typed === "percentage" ? "fee_amount_cents" : "fee_percentage";
    const result = calculatedFee(values);
    if (result === values[other]) return;
    setValue(other, result, { shouldDirty: true });
    return result && (other === "fee_percentage" ? `${result}%` : `R$ ${result}`);
  }

  const typing = (fee_typed: FeeValues["fee_typed"]) => ({
    onChange: () => {
      setValue("fee_typed", fee_typed);
      setMessage("");
      clearErrors(["fee_amount_cents", "fee_percentage"]);
    },
    onBlur: () => void calculate(),
  });

  function helpOf(calculated: string | false, error: unknown) {
    if (calculated) return message ? "Recalculado" : "Calculado";
    return error ? undefined : reservedLine;
  }

  return (
    <>
      <FormField label={label} help={valueHelp} error={errors.value?.message}>
        {(field) => (
          <MoneyField
            {...field}
            {...register("value", {
              onBlur: () => {
                const result = withFee && calculate();
                if (typeof result === "string") setMessage(result && `Honorários recalculados: ${result}.`);
              },
            })}
            autoFocus={first === "value"}
          />
        )}
      </FormField>
      {withFee && (
        <FieldSet className="gap-3" aria-describedby={`${id}-help`}>
          <FieldLegend variant="label" className="mb-0">
            Honorários
          </FieldLegend>
          <p id={`${id}-help`} className="text-sm text-muted-foreground">
            Preencha um; o outro é calculado. {feeHelp}
          </p>
          <div className="grid grid-cols-2 items-start gap-3 large-text:grid-cols-1">
            <FormField
              label="Honorários em reais"
              help={helpOf(typed === "percentage" && amount, errors.fee_amount_cents)}
              error={errors.fee_amount_cents?.message}
            >
              {(field) => (
                <MoneyField
                  {...field}
                  {...register("fee_amount_cents", typing("amount_cents"))}
                  autoFocus={first === "fee"}
                />
              )}
            </FormField>
            <FormField
              label="Honorários em %"
              help={helpOf(typed === "amount_cents" && percentage, errors.fee_percentage)}
              error={errors.fee_percentage?.message}
            >
              {(field) => (
                <Input
                  {...field}
                  {...register("fee_percentage", typing("percentage"))}
                  inputMode="decimal"
                  autoComplete="off"
                  className="tabular-nums"
                />
              )}
            </FormField>
          </div>
          <p role="status" className="sr-only">
            {message}
          </p>
        </FieldSet>
      )}
    </>
  );
}
