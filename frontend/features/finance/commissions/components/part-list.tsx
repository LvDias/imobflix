import { Controller, useWatch, type Control, type UseFormReturn } from "react-hook-form";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Button } from "@/components/ui/button";
import type { HeadingRef } from "../../shared/components/record-sheet";
import type { Confirmation } from "../api/commissions";
import { sumOfParts, sumText } from "../parts";
import type { ConfirmationInput } from "../schemas/confirmation";

export type ReviewFormReturn = UseFormReturn<ConfirmationInput, unknown, Confirmation>;

export function PartList({
  form,
  ids,
  headingRef,
  onAmount,
  onDate,
  onDivide,
}: {
  form: ReviewFormReturn;
  ids: string[];
  headingRef: HeadingRef;
  onAmount: () => void;
  onDate: (index: number, date: string) => void;
  onDivide: () => void;
}) {
  const { errors } = form.formState;
  return (
    <section aria-labelledby="parcelas" className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="parcelas" ref={headingRef} tabIndex={-1} className="font-semibold">
          Parcelas
        </h3>
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={onDivide}>
          Dividir igualmente
        </Button>
      </div>
      {errors.parts?.message && <p className="text-sm text-destructive">{errors.parts.message}</p>}
      {ids.map((id, index) => (
        <fieldset key={id} className="min-w-0 space-y-2">
          <legend className="text-sm font-semibold">Parcela {index + 1}</legend>
          <div className="grid grid-cols-1 items-start gap-x-1 gap-y-2 min-[360px]:grid-cols-[minmax(0,9fr)_minmax(0,11fr)] md:gap-x-2">
            <Controller
              control={form.control}
              name={`parts.${index}.date`}
              render={({ field, fieldState }) => (
                <DateField
                  {...field}
                  label="Data"
                  error={fieldState.error?.message}
                  onChange={(next) => {
                    field.onChange(next);
                    onDate(index, next);
                  }}
                />
              )}
            />
            <FormField label="Valor em reais" error={errors.parts?.[index]?.amount?.message}>
              {(control) => (
                <MoneyField
                  {...control}
                  {...form.register(`parts.${index}.amount`, { onChange: onAmount })}
                  className="pr-1 pl-9"
                />
              )}
            </FormField>
          </div>
        </fieldset>
      ))}
      <Sum control={form.control} />
    </section>
  );
}

function Sum({ control }: { control: Control<ConfirmationInput, unknown, Confirmation> }) {
  const [parts, amount] = useWatch({ control, name: ["parts", "amount"] });
  const sum = sumOfParts(parts);
  return (
    <p role="status" className="text-sm font-semibold tabular-nums empty:sr-only">
      {sum !== undefined && sumText(sum, parseMoney(amount))}
    </p>
  );
}
