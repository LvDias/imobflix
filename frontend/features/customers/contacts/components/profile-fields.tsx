"use client";

import { Controller, useFormContext } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
import { CheckboxList } from "@/features/customers/shared/components/checkbox-list";
import { profileLabels, type ContactProfile } from "@/features/customers/shared/components/contact-profiles";
import { sourceLabels, type LeadSource } from "@/features/customers/shared/components/lead-sources";

type Values = { profiles: ContactProfile[]; source: LeadSource | ""; notes: string };

const profileOptions = Object.entries(profileLabels).map(([id, label]) => ({ id, label }));
const isProfile = (value: string): value is ContactProfile => value in profileLabels;

export function ProfilesField() {
  const { control } = useFormContext<Values>();
  return (
    <Controller
      control={control}
      name="profiles"
      render={({ field: { value, onChange } }) => (
        <FieldSet className="gap-2">
          <FieldLegend variant="label" className="mb-1">
            Perfis (opcional)
          </FieldLegend>
          <CheckboxList
            options={profileOptions}
            value={value}
            onChange={(chosen) => onChange(chosen.filter(isProfile))}
          />
        </FieldSet>
      )}
    />
  );
}

export function SourceField() {
  const { formState, register } = useFormContext<Values>();
  const fromSite = formState.defaultValues?.source === "site";
  return (
    <FormField label="Origem (opcional)" error={formState.errors.source?.message}>
      {(control) => (
        <NativeSelect {...control} {...register("source")}>
          <NativeSelectOption value="">Não informada</NativeSelectOption>
          {Object.entries(sourceLabels)
            .filter(([source]) => source !== "site" || fromSite)
            .map(([source, label]) => (
              <NativeSelectOption key={source} value={source}>
                {label}
              </NativeSelectOption>
            ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

export function NotesField() {
  const { formState, register } = useFormContext<Values>();
  return (
    <FormField label="Anotações (opcional)" error={formState.errors.notes?.message}>
      {(control) => <Textarea {...control} {...register("notes")} />}
    </FormField>
  );
}
