"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { isValidDate } from "@/components/shared/business-date";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { Input } from "@/components/ui/input";
import { useRentalWrites, type Rental } from "../api/use-rentals";
import {
  adjustmentOf,
  adjustmentSchema,
  newAdjustment,
  oneYearAfter,
  toAdjustment,
  type AdjustmentValues,
} from "../schemas/rent-adjustment";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const ways = [
  { value: "percentage", label: "Porcentagem" },
  { value: "agreed", label: "Novo valor" },
];

export function RentAdjustmentForm({
  start: rental,
  propertyId,
  ...props
}: PropertyFormProps<Rental> & { propertyId: string }) {
  const { adjust } = useRentalWrites(propertyId);
  const form = useForm<AdjustmentValues>({ resolver: zodResolver(adjustmentSchema(rental)), defaultValues: newAdjustment });
  const { control, formState, getValues, register, setValue } = form;
  const { errors } = formState;
  const values = useWatch({ control }) as AdjustmentValues;
  const { from, to, isEarly, isLower } = adjustmentOf(rental, values);
  const proposed = useRef("");

  // A tick is for the numbers that were on the screen.
  function clearTicks() {
    setValue("confirms_lower_rent", false);
    setValue("confirms_early_adjustment", false);
  }

  function proposeNext(startsOn: string) {
    if (!isValidDate(startsOn) || getValues("next_adjustment_on") !== proposed.current) return;
    proposed.current = oneYearAfter(startsOn);
    setValue("next_adjustment_on", proposed.current, { shouldValidate: formState.isSubmitted });
  }

  return (
    <PropertyForm
      {...props}
      form={form}
      notice={`Aluguel reajustado para R$ ${formatMoney(to ?? from)}.`}
      submitLabel="Salvar reajuste"
      unconfirmed={() => "Não deu para confirmar se o reajuste foi salvo. Confira na locação antes de tentar de novo."}
      before={async () => true}
      save={(sent) => adjust(rental.id, toAdjustment(rental, sent))}
    >
      <Controller
        control={control}
        name="way"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Como foi combinado"
            options={ways}
            error={errors.way?.message}
            onValueChange={(way) => {
              clearTicks();
              onChange(way);
            }}
            className="gap-0"
          />
        )}
      />
      {values.way === "percentage" && (
        <FormField
          label="Reajuste (%)"
          help="Exemplo: 4,82. Para diminuir, use o sinal de menos."
          error={errors.percentage?.message}
        >
          {/* Not the numeric keyboard: on some phones it has no minus sign. */}
          {(field) => (
            <Input
              {...field}
              {...register("percentage", { onChange: clearTicks })}
              autoComplete="off"
              className="tabular-nums"
            />
          )}
        </FormField>
      )}
      {values.way === "agreed" && (
        <FormField label="Novo aluguel por mês" error={errors.agreed_rent_cents?.message}>
          {(field) => <MoneyField {...field} {...register("agreed_rent_cents", { onChange: clearTicks })} />}
        </FormField>
      )}
      <Controller
        control={control}
        name="starts_on"
        render={({ field: { onChange, ...field } }) => (
          <DateField
            {...field}
            label="Vale a partir de"
            error={errors.starts_on?.message}
            onChange={(day: string) => {
              clearTicks();
              onChange(day);
              proposeNext(day);
            }}
          />
        )}
      />
      <Controller
        control={control}
        name="next_adjustment_on"
        render={({ field }) => (
          <DateField
            {...field}
            label="Próximo reajuste (opcional)"
            help="Vazio, o sistema não avisa."
            error={errors.next_adjustment_on?.message}
          />
        )}
      />
      <div className="space-y-1 text-sm">
        <p aria-live="polite" className="tabular-nums">
          {to === undefined
            ? `Aluguel antes do reajuste: R$ ${formatMoney(from)} por mês.`
            : `De R$ ${formatMoney(from)} para R$ ${formatMoney(to)} por mês.`}
        </p>
        <p className="text-muted-foreground">O preço anunciado do imóvel não muda.</p>
      </div>
      {/* Also when only the API asked for it. */}
      {(isLower || values.confirms_lower_rent || errors.confirms_lower_rent) && (
        <Controller
          control={control}
          name="confirms_lower_rent"
          render={({ field: { onChange, value, ...field } }) => (
            <CheckboxRow
              {...field}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              label="Confirmo a redução"
              hint="O aluguel vai diminuir."
              error={errors.confirms_lower_rent?.message}
            />
          )}
        />
      )}
      {(isEarly || values.confirms_early_adjustment || errors.confirms_early_adjustment) && (
        <Controller
          control={control}
          name="confirms_early_adjustment"
          render={({ field: { onChange, value, ...field } }) => (
            <CheckboxRow
              {...field}
              checked={value}
              onCheckedChange={(checked) => onChange(checked === true)}
              label="Confirmo o reajuste antes de um ano"
              hint="Ainda não faz um ano do início ou do último reajuste. Confira se a lei permite."
              error={errors.confirms_early_adjustment?.message}
            />
          )}
        />
      )}
    </PropertyForm>
  );
}
