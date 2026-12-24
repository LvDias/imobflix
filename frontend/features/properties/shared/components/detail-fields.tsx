"use client";

import { useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import {
  choiceLabels,
  countLabels,
  totalAreaField,
  type AreaField,
  type ChoiceField,
  type CountField,
  type Details,
} from "../details";
import { areaUnitOf, hasField, privateAreaLabel, totalAreaLabel } from "../fields";
import type { Category } from "../options";

type DetailField = "private_area" | "total_area" | CountField | ChoiceField;

const allFields: DetailField[] = [
  "private_area",
  "total_area",
  "bedrooms",
  "suites",
  "bathrooms",
  "private_bathroom",
  "rooms",
  "floors",
  "parking_spaces",
  "floor",
  "built_in",
  "furnished",
];

const isChoice = (field: DetailField): field is ChoiceField => field in choiceLabels;

export function DetailFields({ category, only = allFields }: { category: Category; only?: DetailField[] }) {
  return allFields
    .filter((field) => only.includes(field) && (field === "total_area" || hasField(category, field)))
    .map((field) => {
      if (field === "private_area") {
        return <AreaInput key={field} name={field} label={privateAreaLabel(category)} unit="m²" />;
      }
      if (field === "total_area") {
        const unit = areaUnitOf(category) === "hectare" ? "hectares" : "m²";
        const name = totalAreaField(category);
        return <AreaInput key={name} name={name} label={totalAreaLabel(category)} unit={unit} />;
      }
      if (isChoice(field)) return <ChoiceInput key={field} name={field} label={choiceLabels[field]} />;
      return <CountInput key={field} name={field} />;
    });
}

function AreaInput({ name, label, unit }: { name: AreaField; label: string; unit: string }) {
  const { formState, register } = useFormContext<Details>();
  return (
    <FormField label={`${label} (${unit})`} error={formState.errors[name]?.message}>
      {(control) => (
        <Input {...control} {...register(name)} inputMode="decimal" autoComplete="off" className="tabular-nums" />
      )}
    </FormField>
  );
}

function CountInput({ name }: { name: CountField }) {
  const { formState, register } = useFormContext<Details>();
  return (
    <FormField label={countLabels[name]} error={formState.errors[name]?.message}>
      {(control) => (
        <Input {...control} {...register(name)} inputMode="numeric" autoComplete="off" className="tabular-nums" />
      )}
    </FormField>
  );
}

export function ChoiceInput<Name extends string>({ name, label }: { name: Name; label: string }) {
  const { formState, register } = useFormContext<Record<string, string>>();
  return (
    <FormField label={label} error={formState.errors[name]?.message}>
      {(control) => (
        <NativeSelect {...control} {...register(name)}>
          <NativeSelectOption value="">Não informado</NativeSelectOption>
          <NativeSelectOption value="yes">Sim</NativeSelectOption>
          <NativeSelectOption value="no">Não</NativeSelectOption>
        </NativeSelect>
      )}
    </FormField>
  );
}
