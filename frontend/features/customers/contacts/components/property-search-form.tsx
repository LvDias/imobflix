"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { Controller, FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { ClosedGroup } from "@/components/shared/closed-group";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { MoneyField } from "@/components/shared/money-field";
import { CityField, StateField } from "@/components/shared/place-fields";
import { categoryGroups, categoryLabels } from "@/components/shared/property-text";
import { RadioField } from "@/components/shared/radio-field";
import { nothingYet } from "@/components/shared/record-rows";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { TagField } from "@/components/shared/tag-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { ApiError } from "@/lib/api/client";
import { usePropertySearchWrites, type StoredSearch } from "../api/use-property-search";
import { districtProblem, searchSchema, toSearch, toSearchValues, type SearchValues } from "../schemas/property-search";

const purposes = [
  { value: "sale", label: "Comprar" },
  { value: "rent", label: "Alugar" },
  { value: "any", label: "Não sei ainda" },
];
const groups = categoryGroups.map(({ label, categories }) => ({
  label,
  options: categories.map((id) => ({ id, label: categoryLabels[id] })),
}));
const allCategories = categoryGroups.flatMap(({ categories }) => categories);
const fieldNames = { price_from_cents: "price_from", price_to_cents: "price_to" };

export function PropertySearchForm({
  contactId,
  stored,
  onSaved,
}: {
  contactId: string;
  stored: StoredSearch | null;
  onSaved: () => void;
}) {
  const { save, reload } = usePropertySearchWrites(contactId);
  // What the form started from: another version comes only when the person asks for it.
  const [start, setStart] = useState(stored);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(undefined, { recordId: contactId });
  const rereadAfterDoubt = useRereadAfterDoubt(reload);
  const afterRedraw = useAfterRedraw();
  const form = useForm<SearchValues>({
    resolver: zodResolver(searchSchema),
    defaultValues: toSearchValues(stored?.search),
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const isRent = useWatch({ control, name: "purpose" }) === "rent";

  async function submit(values: SearchValues) {
    setFailure(undefined);
    try {
      await save({ search: toSearch(values), version: start?.version ?? null });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) void reload().catch(() => {});
      rereadAfterDoubt(error);
      if (saidLate(error) || showFieldFailure(form, error, fieldNames) || !(error instanceof Error)) return;
      setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("O que procura foi salvo.");
    onSaved();
  }

  // What somebody else changed comes in, under what was typed here.
  async function onReload() {
    const now = (await reload()) ?? null;
    const before = toSearchValues(start?.search);
    const current = toSearchValues(now?.search);
    const typed = Object.entries(form.getValues()).filter(
      ([name, value]) => JSON.stringify(value) !== JSON.stringify(before[name as keyof SearchValues]),
    );
    form.reset(current);
    form.reset({ ...current, ...Object.fromEntries(typed) }, { keepDefaultValues: true });
    setStart(now);
    setFailure(undefined);
    afterRedraw(() => form.setFocus("city"));
  }

  return (
    <FormProvider {...form}>
      <form noValidate className="space-y-6" onSubmit={(event) => void form.handleSubmit(submit)(event)}>
        {failure && <SaveFailure error={failure} onReload={onReload} keepsTyped />}
        <p className="text-sm text-muted-foreground">Preencha só o que o cliente disse. Tudo é opcional.</p>
        <Controller
          control={control}
          name="purpose"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="O cliente quer"
              options={purposes}
              error={errors.purpose?.message}
              onValueChange={onChange}
              className="flex flex-wrap gap-x-6 gap-y-0"
            />
          )}
        />
        <CityField label="Cidade" />
        <StateField label="Estado" />
        <Controller
          control={control}
          name="districts"
          render={({ field, fieldState }) => (
            <TagField
              {...field}
              label="Bairros"
              help="Digite um bairro e toque em Adicionar. Escreva o bairro como está no imóvel."
              problemOf={districtProblem}
              error={fieldState.error?.message}
            />
          )}
        />
        <ClosedGroup<SearchValues>
          title="Tipos de imóvel"
          startsOpen={Boolean(stored?.search.categories.length)}
          names={["categories"]}
          summary={({ categories }) => categories.map((category) => categoryLabels[category]).join(", ") || nothingYet}
        >
          <Controller
            control={control}
            name="categories"
            render={({ field: { value, onChange } }) => (
              <FieldSet aria-label="Tipos de imóvel" className="gap-4">
                {groups.map(({ label, options }) => (
                  <FieldSet key={label} className="gap-1">
                    <FieldLegend variant="label" className="mb-1 text-muted-foreground">
                      {label}
                    </FieldLegend>
                    <CheckboxList
                      options={options}
                      value={value}
                      onChange={(chosen) => onChange(allCategories.filter((category) => chosen.includes(category)))}
                    />
                  </FieldSet>
                ))}
              </FieldSet>
            )}
          />
        </ClosedGroup>
        <FormField label="Quartos" error={errors.bedrooms_from?.message}>
          {(field) => (
            <NativeSelect {...field} {...register("bedrooms_from")}>
              <NativeSelectOption value="">Tanto faz</NativeSelectOption>
              {["1", "2", "3", "4", "5"].map((count) => (
                <NativeSelectOption key={count} value={count}>
                  {count} ou mais
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
        <FormField label="Preço de" error={errors.price_from?.message}>
          {(field) => <MoneyField {...field} {...register("price_from")} />}
        </FormField>
        <FormField
          label="Preço até"
          help={isRent ? "Só o aluguel, sem condomínio e IPTU." : undefined}
          error={errors.price_to?.message}
        >
          {(field) => <MoneyField {...field} {...register("price_to")} />}
        </FormField>
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
      </form>
    </FormProvider>
  );
}
