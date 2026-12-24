import { z } from "zod";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import type { Property, PropertyChange } from "../../shared/api/use-properties";
import { fromChoice, toChoice } from "../../shared/details";
import { hasRent, hasSale, type Guarantee, type Purpose } from "../../shared/options";

export type PriceValues = {
  sale_price: string;
  rent: string;
  condominium_fee: string;
  property_tax: string;
  property_tax_period: string;
  guarantees: Guarantee[];
  available_from: string;
  accepts_financing: string;
  accepts_exchange: string;
};

const money = (cents: number | null | undefined) => (typeof cents === "number" ? formatMoney(cents) : "");

export const toPrices = (property: Property): PriceValues => ({
  sale_price: money(property.sale_price_cents),
  rent: money(property.rent_cents),
  condominium_fee: money(property.condominium_fee_cents),
  property_tax: money(property.property_tax_cents),
  property_tax_period: property.property_tax_period ?? "",
  guarantees: property.guarantees,
  available_from: property.available_from ?? "",
  accepts_financing: toChoice(property.accepts_financing),
  accepts_exchange: toChoice(property.accepts_exchange),
});

export const pricesSchema = z.custom<PriceValues>().superRefine((values, context) => {
  const report = (field: keyof PriceValues, message: string) =>
    context.addIssue({ code: "custom", path: [field], message });
  for (const field of ["sale_price", "rent"] as const) {
    if (values[field].trim() && !parseMoney(values[field])) report(field, invalidMoney);
  }
  for (const field of ["condominium_fee", "property_tax"] as const) {
    if (values[field].trim() && parseMoney(values[field]) === undefined) report(field, invalidMoney);
  }
  if (values.property_tax.trim() && !values.property_tax_period) {
    report("property_tax_period", "Informe o valor do IPTU e se ele é por mês ou por ano.");
  }
  if (values.available_from === "incomplete") report("available_from", "Informe uma data válida.");
});

const taxPeriod = (period: string) => (period === "monthly" || period === "yearly" ? period : null);

export function toPriceChange(values: PriceValues, purpose: Purpose): PropertyChange {
  const tax = parseMoney(values.property_tax) ?? null;
  return {
    ...(hasSale(purpose) && {
      sale_price_cents: parseMoney(values.sale_price) ?? null,
      accepts_financing: fromChoice(values.accepts_financing),
      accepts_exchange: fromChoice(values.accepts_exchange),
    }),
    ...(hasRent(purpose) && {
      rent_cents: parseMoney(values.rent) ?? null,
      guarantees: values.guarantees,
      available_from: values.available_from || null,
    }),
    condominium_fee_cents: parseMoney(values.condominium_fee) ?? null,
    property_tax_cents: tax,
    property_tax_period: tax === null ? null : taxPeriod(values.property_tax_period),
  };
}
