import { formatDay } from "@/components/shared/dates";
import { formatMoney } from "@/components/shared/money";
import type { Development, DevelopmentSummary, FloorPlan, PriceList } from "./api/use-developments";
import { counted, formatArea, formatNumber } from "../shared/format";

export type Works = NonNullable<Development["works"]>;

export const worksLabels: Record<Works, string> = {
  planned: "Na planta",
  under_construction: "Em obras",
  ready: "Pronto",
};

/** "2028-12" as "12/2028". */
export const formatMonth = (month: string) => month.split("-").reverse().join("/");

type Ranges = Pick<DevelopmentSummary, "area_range" | "bedrooms_range">;

export function rangesText({ area_range: area, bedrooms_range: bedrooms }: Ranges) {
  const areas =
    area && `${Number(area.from) === Number(area.to) ? "" : `${formatNumber(area.from)} a `}${formatArea(area.to, area.unit)}`;
  const rooms =
    bedrooms &&
    (bedrooms.from === bedrooms.to
      ? counted(bedrooms.to, "quarto", "quartos")
      : `${bedrooms.from} a ${counted(bedrooms.to, "quarto", "quartos")}`);
  return [areas, rooms].filter(Boolean).join(" · ");
}

export const worksText = ({ works, delivery_month }: Pick<DevelopmentSummary, "works" | "delivery_month">) =>
  [works && worksLabels[works], delivery_month && `Entrega em ${formatMonth(delivery_month)}`].filter(Boolean).join(" · ");

export function lowestPriceText({
  has_only_unavailable_plans,
  lowest_price_cents: cents,
}: Pick<DevelopmentSummary, "has_only_unavailable_plans" | "lowest_price_cents">) {
  if (has_only_unavailable_plans) return "Nenhuma planta disponível";
  return typeof cents === "number" ? `a partir de R$ ${formatMoney(cents)}` : "Preço não informado";
}

export function termsText(price: Omit<NonNullable<FloorPlan["price"]>, "price_cents">) {
  const { down_payment_cents: down, installment_cents: installment } = price;
  return [
    typeof down === "number" && `Entrada R$ ${formatMoney(down)}`,
    typeof installment === "number" && `Parcela R$ ${formatMoney(installment)} por mês`,
  ]
    .filter(Boolean)
    .join(" · ");
}

export const expiredText = (day: string) => `Tabela vencida em ${formatDay(day)}. Confirme com a construtora.`;

export const daysText = ({ starts_on, ends_on }: Pick<PriceList, "starts_on" | "ends_on">) =>
  ends_on ? `${formatDay(starts_on)} a ${formatDay(ends_on)}` : `${formatDay(starts_on)}, sem data para acabar`;
