"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown } from "lucide-react";
import { useId, useState } from "react";
import { flushSync } from "react-dom";
import { Controller, FormProvider, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { AddressFields } from "@/components/shared/address-fields";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter, isUnconfirmed, useAfterSuccess, useLateFailure } from "@/components/shared/form-sheet";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { usePlaces, usePropertyWrites, type Property } from "../../shared/api/use-properties";
import { CategorySelect } from "../../shared/components/category-select";
import { DetailFields } from "../../shared/components/detail-fields";
import { usePlaceSuggestions } from "../../shared/components/place-suggestions";
import { emptyDetails, totalAreaField } from "../../shared/details";
import { hasRent, hasSale, keysOf, purposeLabels } from "../../shared/options";
import { emptyProperty, newPropertySchema, toNewProperty, type NewPropertyValues } from "../schemas/new-property";

const purposes = keysOf(purposeLabels).map((value) => ({ value, label: purposeLabels[value] }));

const checkFirst = "Confira em Imóveis antes de salvar de novo.";

export function NewPropertyForm({
  onCreated,
  onClose,
}: {
  onCreated: (property: Property) => void;
  onClose: () => void;
}) {
  const id = useId();
  const actionIdOf = useActionId();
  const [more, setMore] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(mayBeSaved("Cadastrar imóvel", checkFirst));
  const afterSuccess = useAfterSuccess();
  const { register: registerProperty } = usePropertyWrites();
  const form = useForm<NewPropertyValues>({ resolver: zodResolver(newPropertySchema), defaultValues: emptyProperty });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const [purpose, category, state, city] = useWatch({ control, name: ["purpose", "category", "state", "city"] });
  const { suggestions, lists } = usePlaceSuggestions(usePlaces().data, state, city);

  // An error in a closed part would leave the person without an explanation.
  const showMore = () => flushSync(() => setMore(true));

  const submit = form.handleSubmit(
    async (values) => {
      setFailure(undefined);
      const body = toNewProperty(values, actionIdOf(values));
      if (!body) return;
      try {
        const property = await registerProperty(body);
        toast.success(`Imóvel cadastrado: ${property.code}.`);
        afterSuccess(() => onCreated(property), onClose);
      } catch (error) {
        if (saidLate(error)) return;
        showMore();
        const names = { sale_price_cents: "sale_price", rent_cents: "rent", total_area: totalAreaField(body.category) };
        if (!showFieldFailure(form, error, names) && error instanceof Error) setFailure(error);
      }
    },
    (invalid) => {
      const names = Object.keys(invalid) as (keyof NewPropertyValues)[];
      if (!names.some((name) => name in emptyDetails)) return;
      showMore();
      if (names.every((name) => name in emptyDetails)) form.setFocus(names[0]);
    },
  );

  return (
    <FormProvider {...form}>
      <form
        noValidate
        className="space-y-6"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void submit();
        }}
      >
        {failure && (
          <SaveFailure error={failure}>
            {isUnconfirmed(failure) && <p>{checkFirst}</p>}
          </SaveFailure>
        )}
        <Controller
          control={control}
          name="purpose"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="Finalidade"
              options={purposes}
              error={errors.purpose?.message}
              onValueChange={onChange}
              className="gap-0"
            />
          )}
        />
        <FormField label="Categoria" error={errors.category?.message}>
          {(field) => <CategorySelect {...field} {...register("category")} empty="Escolha" />}
        </FormField>
        <AddressFields fields={["state"]} />
        <AddressFields fields={["city"]} suggestions={suggestions} />
        <AddressFields fields={["district"]} suggestions={suggestions} />
        {lists}
        {purpose && hasSale(purpose) && (
          <FormField label="Preço de venda (opcional)" error={errors.sale_price?.message}>
            {(field) => <MoneyField {...field} {...register("sale_price")} />}
          </FormField>
        )}
        {purpose && hasRent(purpose) && (
          <FormField label="Aluguel por mês (opcional)" error={errors.rent?.message}>
            {(field) => <MoneyField {...field} {...register("rent")} />}
          </FormField>
        )}
        {category && (
          <div className="space-y-6">
            <Button
              variant="outline"
              type="button"
              className="h-11 md:h-9"
              aria-expanded={more}
              aria-controls={id}
              onClick={() => setMore(!more)}
            >
              Mais dados
              <ChevronDown className={more ? "rotate-180" : undefined} aria-hidden />
            </Button>
            <div id={id} hidden={!more} className="space-y-6">
              <DetailFields
                category={category}
                only={["private_area", "total_area", "bedrooms", "suites", "bathrooms", "parking_spaces"]}
              />
            </div>
          </div>
        )}
        <p className="text-sm text-muted-foreground">
          Só finalidade, categoria, estado, cidade e bairro são obrigatórios.
        </p>
        <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
      </form>
    </FormProvider>
  );
}
