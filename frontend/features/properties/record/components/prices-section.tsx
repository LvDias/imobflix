"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { createContext, useContext } from "react";
import { Controller, useForm } from "react-hook-form";
import { FilledValues } from "@/components/shared/filled-values";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { DateField } from "@/components/shared/date-field";
import { formatDay } from "@/components/shared/dates";
import { FormField } from "@/components/shared/form-field";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { usePropertyWrites, type Property, type PropertyOverview } from "../../shared/api/use-properties";
import { nothingYet } from "@/components/shared/record-rows";
import { ChoiceInput } from "../../shared/components/detail-fields";
import { guaranteeLabels, hasRent, hasSale, keysOf } from "../../shared/options";
import { pricesSchema, toPriceChange, toPrices, type PriceValues } from "../schemas/prices";
import type { DealSlots } from "./deal-slots";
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

const amount = (cents: number | null | undefined, after?: string) =>
  typeof cents === "number" && (
    <>
      <Money cents={cents} />
      {after}
    </>
  );

export function priceSummary({ purpose, rent_cents, sale_price_cents }: Property | PropertyOverview) {
  const prices = [
    hasSale(purpose) && typeof sale_price_cents === "number" && `R$ ${formatMoney(sale_price_cents)}`,
    hasRent(purpose) && typeof rent_cents === "number" && `R$ ${formatMoney(rent_cents)} por mês`,
  ];
  return prices.filter(Boolean).join(" · ") || nothingYet;
}

const HasOpenDeals = createContext(false);

export function PricesSection({ Deals, ...props }: SectionProps & { Deals?: DealSlots["Counts"] }) {
  const { property } = props;
  const section = (
    <EditableSection {...props} Form={PricesForm} summary={priceSummary(property)}>
      <PriceValuesOf property={property} />
      {property.has_price_history && <PriceHistory propertyId={property.id} />}
    </EditableSection>
  );
  if (!Deals) return section;
  return <Deals propertyId={property.id}>{({ open }) => <HasOpenDeals value={open > 0}>{section}</HasOpenDeals>}</Deals>;
}

export function PriceValuesOf({ property }: { property: Property | PropertyOverview }) {
  const { available_from, purpose, property_tax_period } = property;
  const sale = hasSale(purpose);
  const rent = hasRent(purpose);
  return (
    <FilledValues
      rows={[
        sale && { label: "Preço de venda", value: amount(property.sale_price_cents) },
        rent && { label: "Aluguel por mês", value: amount(property.rent_cents) },
        { label: "Condomínio por mês", value: amount(property.condominium_fee_cents) },
        {
          label: "IPTU",
          value: amount(property.property_tax_cents, property_tax_period === "yearly" ? " por ano" : " por mês"),
        },
        sale && { label: "Aceita financiamento", value: yesOrNo(property.accepts_financing) },
        sale && { label: "Aceita permuta", value: yesOrNo(property.accepts_exchange) },
        rent && { label: "Garantias aceitas", value: property.guarantees.map((name) => guaranteeLabels[name]).join(", ") },
        rent && {
          label: "Disponível a partir de",
          value: available_from && <time dateTime={available_from}>{formatDay(available_from)}</time>,
        },
      ]}
    />
  );
}

function PricesForm(props: PropertyFormProps) {
  const { property } = props;
  const { purpose } = property;
  const { updatePrices } = usePropertyWrites();
  const form = useForm<PriceValues>({ resolver: zodResolver(pricesSchema), defaultValues: toPrices(property) });
  const { control, formState, register } = form;
  const { errors } = formState;
  const hasOpenDeals = useContext(HasOpenDeals);
  const moneyField = (name: "sale_price" | "rent" | "condominium_fee" | "property_tax", label: string, help?: string) => (
    <FormField label={label} help={help} error={errors[name]?.message}>
      {(field) => <MoneyField {...field} {...register(name)} />}
    </FormField>
  );

  return (
    <PropertyForm
      {...props}
      form={form}
      fieldNames={fieldNames}
      save={(values) => updatePrices(property, toPriceChange(values, purpose))}
    >
      {hasSale(purpose) && moneyField("sale_price", "Preço de venda", hasOpenDeals ? "Os negócios em andamento continuam com o valor deles." : undefined)}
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
