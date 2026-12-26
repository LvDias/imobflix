"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { useActionId } from "@/components/shared/use-action-id";
import { Input } from "@/components/ui/input";
import { RecordForm, type RecordFormProps } from "../../record/components/record-form";
import { CategorySelect } from "../../shared/components/category-select";
import { DetailFields } from "../../shared/components/detail-fields";
import { totalAreaField } from "../../shared/details";
import { keysOf, type Category } from "../../shared/options";
import { useDevelopmentWrites, useFloorPlanWrites, type FloorPlan } from "../api/use-developments";
import {
  floorPlanSchema,
  planDetails,
  toFloorPlan,
  toFloorPlanTerms,
  type Availability,
  type FloorPlanValues,
} from "../schemas/floor-plan";

export const availabilityLabels: Record<Availability, string> = {
  available: "Disponível",
  few_units: "Poucas unidades",
  unavailable: "Indisponível",
};
const availabilities = keysOf(availabilityLabels).map((value) => ({ value, label: availabilityLabels[value] }));

// Without a plan, it adds one. `id` is the one of the development.
export type PlanRecord = { id: string; plan: FloorPlan | undefined; category: Category };

export function FloorPlanForm({
  record: { id, plan, category: firstCategory },
  onPlanSaved,
  ...props
}: RecordFormProps<PlanRecord> & { onPlanSaved: (id: string) => void }) {
  const actionIdOf = useActionId();
  const { refresh } = useDevelopmentWrites();
  const { add, update } = useFloorPlanWrites(id);
  const form = useForm<FloorPlanValues>({
    resolver: zodResolver(floorPlanSchema),
    defaultValues: toFloorPlan(plan, firstCategory),
  });
  const { control, formState, register } = form;
  const { errors } = formState;
  const category = useWatch({ control, name: "category" });

  return (
    <RecordForm
      {...props}
      form={form}
      recordId={plan?.id}
      goneText="Esta planta não existe mais. O que você digitou não foi salvo."
      done={plan ? "Planta salva." : "Planta adicionada."}
      fieldNames={{ total_area: totalAreaField(category) }}
      onGone={() => void refresh(id)}
      save={async (values) => {
        const terms = toFloorPlanTerms(values);
        onPlanSaved((await (plan ? update(plan, terms) : add(actionIdOf(terms), terms))).id);
      }}
    >
      <FormField
        label="Nome da planta"
        help="Exemplo: 2 quartos com suíte. Use o tipo, não o número da unidade."
        error={errors.name?.message}
      >
        {(field) => <Input {...field} {...register("name")} autoComplete="off" />}
      </FormField>
      <FormField label="Categoria" error={errors.category?.message}>
        {(field) => <CategorySelect {...field} {...register("category")} />}
      </FormField>
      <DetailFields category={category} only={[...planDetails]} />
      <Controller
        control={control}
        name="availability"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Disponibilidade"
            options={availabilities}
            error={errors.availability?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
      <p className="text-sm text-muted-foreground">O preço fica na tabela.</p>
    </RecordForm>
  );
}
