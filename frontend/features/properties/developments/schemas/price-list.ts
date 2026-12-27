import { z } from "zod";
import { invalidDate, isValidDate } from "@/components/shared/business-date";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import type { FloorPlan, PriceListDetail } from "../api/use-developments";
import type { PriceListTerms } from "../api/use-price-lists";

export type PriceValues = { price: string; down: string; installment: string };
// The prices go by the id of the floor plan.
export type PriceListValues = { starts_on: string; ends_on: string; prices: Record<string, PriceValues> };

export const noPrice: PriceValues = { price: "", down: "", installment: "" };
export const priceFields = ["price", "down", "installment"] as const;

// The limits and the texts of the API.
const maxCents = 99_999_999_999;
const aboveLimit = "Informe um valor de zero até R$ 999.999.999,99.";

const typed = (cents: number | null | undefined) => (typeof cents === "number" ? formatMoney(cents) : "");
const centsOf = (text: string) => (text.trim() ? parseMoney(text) : null);

/** The values that the form starts from: the days only when the same list is being corrected. */
export function toPriceList(
  plans: Pick<FloorPlan, "id">[],
  source: PriceListDetail | null,
  keepsDays: boolean,
): PriceListValues {
  const prices = plans.map(({ id }) => {
    const saved = source?.prices.find(({ floor_plan_id }) => floor_plan_id === id);
    return [
      id,
      saved
        ? {
            price: typed(saved.price_cents),
            down: typed(saved.down_payment_cents),
            installment: typed(saved.installment_cents),
          }
        : noPrice,
    ];
  });
  return {
    starts_on: (keepsDays && source?.starts_on) || "",
    ends_on: (keepsDays && source?.ends_on) || "",
    prices: Object.fromEntries(prices),
  };
}

/** What the API has now, with what the person had changed over what the form had read. */
export function keepTyped(now: PriceListValues, before: PriceListValues, current: PriceListValues): PriceListValues {
  const keep = (saved: string, read: string, value: string) => (value === read ? saved : value);
  return {
    starts_on: keep(now.starts_on, before.starts_on, current.starts_on),
    ends_on: keep(now.ends_on, before.ends_on, current.ends_on),
    prices: Object.fromEntries(
      Object.entries(now.prices).map(([id, saved]) => {
        const read = before.prices[id] ?? noPrice;
        const value = current.prices[id] ?? read;
        const kept = priceFields.map((field) => [field, keep(saved[field], read[field], value[field])]);
        return [id, { ...saved, ...Object.fromEntries(kept) }];
      }),
    ),
  };
}

export const isSamePrice = (one: PriceValues, other: PriceValues) =>
  priceFields.every((field) => centsOf(one[field]) === centsOf(other[field]));

export const priceListSchema = (planIds: string[], needsPrice = true) =>
  z.custom<PriceListValues>().superRefine(({ starts_on, ends_on, prices }, context) => {
    const report = (path: string[], message: string) => context.addIssue({ code: "custom", path, message });
    if (!starts_on) report(["starts_on"], "Informe a partir de quando a tabela vale.");
    else if (!isValidDate(starts_on)) report(["starts_on"], invalidDate);
    if (ends_on && !isValidDate(ends_on)) report(["ends_on"], invalidDate);
    else if (ends_on && isValidDate(starts_on) && ends_on < starts_on) {
      report(["ends_on"], "O último dia não pode ser antes do primeiro.");
    }

    for (const id of planIds) {
      const { price, down, installment } = prices[id];
      const cents = centsOf(price);
      if (cents === undefined || cents === 0) report(["prices", id, "price"], invalidMoney);
      else if (cents === null && (down.trim() || installment.trim())) {
        report(["prices", id, "price"], "Informe também o preço.");
      } else if (cents !== null && cents > maxCents) {
        report(["prices", id, "price"], "Informe um valor maior que zero, até R$ 999.999.999,99.");
      }
      const first = centsOf(down);
      if (first === undefined) report(["prices", id, "down"], invalidMoney);
      else if (first !== null && cents && first > cents) {
        report(["prices", id, "down"], "A entrada não pode passar do preço.");
      } else if (first !== null && first > maxCents) report(["prices", id, "down"], aboveLimit);
      const monthly = centsOf(installment);
      if (monthly === undefined) report(["prices", id, "installment"], invalidMoney);
      else if (monthly !== null && monthly > maxCents) report(["prices", id, "installment"], aboveLimit);
    }
    const isEmpty = planIds.every((id) => priceFields.every((field) => !prices[id][field].trim()));
    if (needsPrice && isEmpty && planIds[0]) report(["prices", planIds[0], "price"], "Informe o preço de pelo menos uma planta.");
  });

export const toPriceListTerms = ({ starts_on, ends_on, prices }: PriceListValues, planIds: string[]): PriceListTerms => ({
  starts_on,
  ends_on: ends_on || null,
  prices: planIds.map((id) => ({
    floor_plan_id: id,
    price_cents: centsOf(prices[id].price) ?? null,
    down_payment_cents: centsOf(prices[id].down) ?? null,
    installment_cents: centsOf(prices[id].installment) ?? null,
  })),
});

const apiFields: Record<string, (typeof priceFields)[number]> = {
  price_cents: "price",
  down_payment_cents: "down",
  installment_cents: "installment",
};

/** The field of the form that `prices[1].down_payment_cents` names, in the order that was sent. */
export function formFieldOf(apiField: string | null | undefined, planIds: string[]) {
  if (apiField === "starts_on" || apiField === "ends_on") return apiField;
  const [, index, name] = /^prices(?:\[(\d+)\](?:\.(\w+))?)?$/.exec(apiField ?? "") ?? [];
  const id = planIds[Number(index ?? 0)];
  if (!apiField?.startsWith("prices") || !id) return undefined;
  return `prices.${id}.${apiFields[name] ?? "price"}` as const;
}

/** "Mudaram 3 preços. 1 planta sem preço." Without a list to compare with, only the second part. */
export function countText(values: PriceListValues, before: PriceListValues, planIds: string[], compares: boolean) {
  const changed = planIds.filter((id) => !isSamePrice(values.prices[id] ?? noPrice, before.prices[id] ?? noPrice)).length;
  const without = planIds.filter((id) => !values.prices[id]?.price.trim()).length;
  return [
    compares &&
      (changed === 0 ? "Nenhum preço mudou." : changed === 1 ? "Mudou 1 preço." : `Mudaram ${changed} preços.`),
    without > 0 && (without === 1 ? "1 planta sem preço." : `${without} plantas sem preço.`),
  ]
    .filter(Boolean)
    .join(" ");
}
