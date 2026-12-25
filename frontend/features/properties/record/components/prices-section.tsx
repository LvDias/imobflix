"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Controller, useForm } from "react-hook-form";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { DateField } from "@/components/shared/date-field";
import { formatDay } from "@/components/shared/dates";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { Value, Values } from "@/components/shared/values";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { usePropertyWrites, type Property, type PropertyOverview } from "../../shared/api/use-properties";
import { nothingYet } from "@/components/shared/record-rows";
import { ChoiceInput } from "../../shared/components/detail-fields";
import { guaranteeLabels, hasRent, hasSale, keysOf } from "../../shared/options";
import { pricesSchema, toPriceChange, toPrices, type PriceValues } from "../schemas/prices";
import { EditableSection, type SectionProps } from "./editable-section";
import { PriceHistory } from "./price-history";
import { PropertyForm, type PropertyFormProps } from "./property-form";

const guarantees = keysOf(guaranteeLabels).map((id) => ({ id, label: guaranteeLabels[id] }));
const taxPeriods = [
  { value: "monthly", label: "Por mês" },
  { value: "yearly", label: "Por ano" },
];
const fieldNames = {
  sale_price_cents: "sale_price",
  rent_cents: "rent",
  condominium_fee_cents: "condominium_fee",
  property_tax_cents: "property_tax",
};

export const yesOrNo = (value: boolean | null | undefined) => typeof value === "boolean" && (value ? "Sim" : "Não");

function Amount({ cents, children }: { cents: number | null | undefined; children?: React.ReactNode }) {
  if (typeof cents !== "number") return <span className="text-muted-foreground">Não informado</span>;
  return (
    <>
      <Money cents={cents} />
      {children}
    </>
  );
}

export function priceSummary({ purpose, rent_cents, sale_price_cents }: Property | PropertyOverview) {
  const prices = [
    hasSale(purpose) && typeof sale_price_cents === "number" && `R$ ${formatMoney(sale_price_cents)}`,
    hasRent(purpose) && typeof rent_cents === "number" && `R$ ${formatMoney(rent_cents)} por mês`,
  ];
  return prices.filter(Boolean).join(" · ") || nothingYet;
}

export function PricesSection(props: SectionProps) {
  const { property } = props;
  return (
    <EditableSection {...props} Form={PricesForm} summary={priceSummary(property)}>
      <PriceValuesOf property={property} />
      {property.has_price_history && <PriceHistory propertyId={property.id} />}
    </EditableSection>
  );
}

export function PriceValuesOf({ property }: { property: Property | PropertyOverview }) {
  const { available_from, purpose, property_tax_period } = property;
  return (
    <Values>
      {hasSale(purpose) && (
        <Value label="Preço de venda">
          <Amount cents={property.sale_price_cents} />
        </Value>
      )}
      {hasRent(purpose) && (
        <Value label="Aluguel por mês">
          <Amount cents={property.rent_cents} />
        </Value>
      )}
      <Value label="Condomínio por mês">
        <Amount cents={property.condominium_fee_cents} />
      </Value>
      <Value label="IPTU">
        <Amount cents={property.property_tax_cents}>{property_tax_period === "yearly" ? " por ano" : " por mês"}</Amount>
      </Value>
      {hasSale(purpose) && (
        <>
          <Value label="Aceita financiamento">{yesOrNo(property.accepts_financing)}</Value>
          <Value label="Aceita permuta">{yesOrNo(property.accepts_exchange)}</Value>
        </>
      )}
      {hasRent(purpose) && (
        <>
          <Value label="Garantias aceitas">{property.guarantees.map((name) => guaranteeLabels[name]).join(", ")}</Value>
          <Value label="Disponível a partir de">
            {available_from && <time dateTime={available_from}>{formatDay(available_from)}</time>}
          </Value>
        </>
      )}
    </Values>
  );
}

function PricesForm(props: PropertyFormProps) {
  const { property } = props;
  const { purpose } = property;
  const { update } = usePropertyWrites();
  const form = useForm<PriceValues>({ resolver: zodResolver(pricesSchema), defaultValues: toPrices(property) });
  const { control, formState, register } = form;
  const { errors } = formState;
  const moneyField = (name: "sale_price" | "rent" | "condominium_fee" | "property_tax", label: string) => (
    <FormField label={label} error={errors[name]?.message}>
      {(field) => <MoneyField {...field} {...register(name)} />}
    </FormField>
  );

  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={fieldNames}
      save={(values) => update(property, toPriceChange(values, purpose))}
    >
      {hasSale(purpose) && moneyField("sale_price", "Preço de venda")}
      {hasRent(purpose) && moneyField("rent", "Aluguel por mês")}
      {moneyField("condominium_fee", "Condomínio por mês")}
      <div className="space-y-3">
        {moneyField("property_tax", "IPTU")}
        <Controller
          control={control}
          name="property_tax_period"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="Valor do IPTU"
              options={taxPeriods}
              error={errors.property_tax_period?.message}
              onValueChange={onChange}
              className="flex flex-wrap gap-x-6 gap-y-0"
            />
          )}
        />
      </div>
      {hasSale(purpose) && (
        <>
          <ChoiceInput name="accepts_financing" label="Aceita financiamento" />
          <ChoiceInput name="accepts_exchange" label="Aceita permuta" />
        </>
      )}
      {hasRent(purpose) && (
        <>
          <Controller
            control={control}
            name="guarantees"
            render={({ field: { value, onChange } }) => (
              <FieldSet className="gap-1">
                <FieldLegend variant="label" className="mb-1">
                  Garantias aceitas
                </FieldLegend>
                <CheckboxList options={guarantees} value={value} onChange={onChange} />
              </FieldSet>
            )}
          />
          <Controller
            control={control}
            name="available_from"
            render={({ field }) => (
              <DateField {...field} label="Disponível a partir de" error={errors.available_from?.message} />
            )}
          />
        </>
      )}
    </PropertyForm>
  );
}
