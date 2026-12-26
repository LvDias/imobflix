"use client";

import { CircleAlert, Minus, Plus } from "lucide-react";
import { useId, useState } from "react";
import { useFormContext, useWatch } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { FieldError, FieldLabel } from "@/components/ui/field";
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

// The small numbers, of one tap or two. The words of the buttons do not repeat the label of the field.
const oneOf = { bedrooms: "Um quarto", suites: "Uma suíte", bathrooms: "Um banheiro", parking_spaces: "Uma vaga" };
type SteppedField = keyof typeof oneOf;
const isStepped = (field: DetailField): field is SteppedField => field in oneOf;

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
      if (isStepped(field)) return <StepInput key={field} name={field} />;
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

// Empty is "not said", and zero is "none": less than zero goes back to empty.
function StepInput({ name }: { name: SteppedField }) {
  const id = useId();
  const [said, setSaid] = useState("");
  const { control, formState, register, setValue } = useFormContext<Details>();
  const typed = useWatch({ control, name }).trim();
  const error = formState.errors[name]?.message;
  const label = countLabels[name];
  const isNumber = /^\d{0,4}$/.test(typed);
  const less = isNumber && typed !== "" ? (Number(typed) === 0 ? "" : String(Number(typed) - 1)) : undefined;
  const more = isNumber && Number(typed) < 9999 ? String(Number(typed) + 1) : undefined;
  const button = (next: string | undefined, words: string, icon: React.ReactNode) => (
    <Button
      type="button"
      variant="outline"
      className="size-11 rounded-full p-0"
      aria-label={`${oneOf[name]} ${words}`}
      aria-disabled={next === undefined}
      onClick={() => {
        if (next === undefined) return;
        setValue(name, next, { shouldDirty: true, shouldValidate: formState.isSubmitted });
        setSaid(`${label}: ${next || "não informado"}`);
      }}
    >
      {icon}
    </Button>
  );
  return (
    <div className="space-y-2 border-b pb-3">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <FieldLabel htmlFor={id} className="w-auto wrap-anywhere">
          {label}
        </FieldLabel>
        <div className="flex items-center gap-1.5">
          {button(less, "a menos", <Minus aria-hidden />)}
          <Input
            {...register(name)}
            id={id}
            aria-invalid={Boolean(error)}
            aria-describedby={error && `${id}-error`}
            inputMode="numeric"
            autoComplete="off"
            className="w-14 px-1 text-center tabular-nums large-text:w-24"
          />
          {button(more, "a mais", <Plus aria-hidden />)}
        </div>
      </div>
      <span role="status" className="sr-only">
        {said}
      </span>
      {error && (
        <FieldError id={`${id}-error`} role={undefined} className="flex items-start gap-1.5">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          <span>{error}</span>
        </FieldError>
      )}
    </div>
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
