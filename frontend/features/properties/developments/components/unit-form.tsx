"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { MoneyField } from "@/components/shared/money-field";
import { useActionId } from "@/components/shared/use-action-id";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { RecordForm, type RecordFormProps } from "../../record/components/record-form";
import type { FloorPlan } from "../api/use-developments";
import { useUnitWrites, type Unit } from "../api/use-units";
import { toUnit, toUnitTerms, unitSchema, type UnitValues } from "../schemas/unit";

export const unitGone = "Esta unidade não existe mais. O que você digitou não foi salvo.";

// Without a unit, it adds one. `id` is the one of the development.
export type UnitRecord = { id: string; unit: Unit | undefined; plans: FloorPlan[] };

export function UnitForm({ record: { id, plans, unit }, ...props }: RecordFormProps<UnitRecord>) {
  const actionIdOf = useActionId();
  const { add, refresh, update } = useUnitWrites(id);
  const form = useForm<UnitValues>({
    resolver: zodResolver(unitSchema),
    defaultValues: toUnit(unit, plans.length === 1 ? plans[0].id : ""),
  });
  const { formState, register } = form;
  const { errors } = formState;

  return (
    <RecordForm
      {...props}
      form={form}
      recordId={unit?.id}
      goneText={unitGone}
      done={unit ? "Unidade salva." : "Unidade adicionada."}
      fieldNames={{ price_cents: "price" }}
      onGone={() => void refresh()}
      save={(values) => {
        const terms = toUnitTerms(values);
        return unit ? update(unit, terms) : add(actionIdOf(terms), terms);
      }}
    >
      <FormField label="Bloco ou torre (se tiver)" error={errors.block?.message}>
        {(field) => <Input {...field} {...register("block")} autoComplete="off" />}
      </FormField>
      <FormField label="Número da unidade" help="Não escreva o nome do cliente." error={errors.number?.message}>
        {(field) => <Input {...field} {...register("number")} autoComplete="off" />}
      </FormField>
      <FormField label="Andar (se tiver)" error={errors.floor?.message}>
        {(field) => <Input {...field} {...register("floor")} autoComplete="off" />}
      </FormField>
      <FormField label="Planta" error={errors.floor_plan_id?.message}>
        {(field) => (
          <NativeSelect {...field} {...register("floor_plan_id")}>
            <NativeSelectOption value="">Escolha a planta</NativeSelectOption>
            {plans.map((plan) => (
              <NativeSelectOption key={plan.id} value={plan.id}>
                {plan.name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <FormField
        label="Preço só desta unidade (se tiver)"
        help="Vazio, vale o preço da planta."
        error={errors.price?.message}
      >
        {(field) => <MoneyField {...field} {...register("price")} />}
      </FormField>
    </RecordForm>
  );
}
