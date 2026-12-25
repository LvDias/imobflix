"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { Value, Values } from "@/components/shared/values";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { usePropertyWrites } from "../../shared/api/use-properties";
import { CategorySelect } from "../../shared/components/category-select";
import { hasField } from "../../shared/fields";
import { automaticTitle } from "../../shared/format";
import { categoryLabels, keysOf, purposeLabels } from "../../shared/options";
import { lossesOf, purposeSchema, type PurposeValues } from "../schemas/purpose";
import { EditableSection, type SectionProps } from "./editable-section";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const purposes = keysOf(purposeLabels).map((value) => ({ value, label: purposeLabels[value] }));
// The deals keep a copy of the title after the owner is erased.
const noContacts =
  "Não escreva nome de pessoa: o título também aparece nos negócios e no Financeiro. Não escreva telefone nem o número do imóvel.";

export function PurposeSection(props: SectionProps) {
  const { category, purpose, title } = props.property;
  return (
    <EditableSection {...props} Form={PurposeForm} summary={purposeLabels[purpose]}>
      <Values>
        <Value label="Finalidade">{purposeLabels[purpose]}</Value>
        <Value label="Categoria">{categoryLabels[category]}</Value>
        <Value label="Título" wide>
          {title}
        </Value>
      </Values>
    </EditableSection>
  );
}

function PurposeForm(props: PropertyFormProps) {
  const { property } = props;
  const { update } = usePropertyWrites();
  const [refusal, setRefusal] = useState<{ choice: string; message: string }>();
  const form = useForm<PurposeValues>({
    resolver: zodResolver(purposeSchema),
    defaultValues: {
      purpose: property.purpose,
      category: property.category,
      title: property.title_is_manual ? property.title : "",
      writes_title: property.title_is_manual,
    },
  });
  const { control, formState, register, setFocus, setValue } = form;
  const [purpose, category, writesTitle] = useWatch({ control, name: ["purpose", "category", "writes_title"] });
  const choice = `${purpose} ${category}`;
  const losses = lossesOf(property, purpose, category);
  const refused = refusal?.choice === choice ? refusal.message : undefined;
  const bedrooms = hasField(category, "bedrooms") ? property.bedrooms : null;
  const automatic = automaticTitle(category, bedrooms, property.district);

  return (
    <PropertyForm
      {...props}
      form={form}
      save={({ title, ...values }) =>
        update(property, {
          purpose: values.purpose,
          category: values.category,
          title: (values.writes_title && title.trim()) || null,
          ...((losses.length > 0 || refused) && { accepts_loss: true }),
        })
      }
      isHandled={(error) => {
        const isLoss = error instanceof ApiError && error.status === 422 && error.detail?.field === "accepts_loss";
        if (isLoss) setRefusal({ choice, message: error.detail?.message ?? "" });
        return isLoss;
      }}
      saveLabel={refused && "Salvar mesmo assim"}
      notice={
        <LossNotice
          key={refused}
          refused={refused}
          text={losses.length > 0 ? `Ao salvar, estes dados saem: ${new Intl.ListFormat("pt-BR").format(losses)}.` : ""}
        />
      }
    >
      <Controller
        control={control}
        name="purpose"
        render={({ field: { onChange, ...field } }) => (
          <RadioField
            {...field}
            legend="Finalidade"
            options={purposes}
            error={formState.errors.purpose?.message}
            onValueChange={onChange}
            className="gap-0"
          />
        )}
      />
      <FormField label="Categoria" error={formState.errors.category?.message}>
        {(field) => <CategorySelect {...field} {...register("category")} />}
      </FormField>
      <div className="space-y-2">
        <Controller
          control={control}
          name="title"
          render={({ field: { value, onChange, ...field } }) => (
            <FormField
              label="Título"
              error={formState.errors.title?.message}
              help={
                <>
                  {writesTitle
                    ? "Você escreveu este título. Ele não muda com os dados."
                    : "Escrito pelo sistema a partir dos dados. Você pode mudar."}{" "}
                  {noContacts}
                </>
              }
            >
              {(aria) => (
                <Input
                  {...aria}
                  {...field}
                  autoComplete="off"
                  value={writesTitle ? value : automatic}
                  onChange={(event) => {
                    onChange(event);
                    setValue("writes_title", true, { shouldDirty: true });
                  }}
                />
              )}
            </FormField>
          )}
        />
        {writesTitle && (
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            onClick={() => {
              setValue("title", "", { shouldDirty: true, shouldValidate: true });
              setValue("writes_title", false, { shouldDirty: true });
              setFocus("title");
            }}
          >
            Voltar ao título automático
          </Button>
        )}
      </div>
      <p role="status" className="sr-only">
        {!writesTitle && automatic !== property.title && `Título: ${automatic}`}
      </p>
    </PropertyForm>
  );
}

function LossNotice({ refused, text }: { refused: string | undefined; text: string }) {
  if (refused) {
    return (
      <div ref={focusOnMount} tabIndex={-1}>
        <Alert>
          <TriangleAlert aria-hidden />
          <AlertDescription className="text-foreground">{refused}</AlertDescription>
        </Alert>
      </div>
    );
  }
  return (
    <div role="status" className="empty:sr-only">
      {text && (
        <Alert role="note">
          <TriangleAlert aria-hidden />
          <AlertDescription className="text-foreground">{text}</AlertDescription>
        </Alert>
      )}
    </div>
  );
}
