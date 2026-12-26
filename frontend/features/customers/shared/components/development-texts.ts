import type { components } from "@/lib/api/schema";
import { formatDay } from "./dates";
import { reais } from "./history-text";
import type { PlanPrice } from "./property-slots";

export const developmentPath = (id: string) => `/imoveis/empreendimentos/${id}`;
export const noPlan = "Planta não escolhida";
export const removedPlan = "Planta removida";
export const unavailablePlan = "Esta planta está marcada como Indisponível. Confirme com a construtora.";
export const unitInDescription = "Escreva o número da unidade na descrição, não no título.";

// The sentence of the page of the development: a feature never imports another.
export const expiredList = (day: string) => `Tabela vencida em ${formatDay(day)}. Confirme com a construtora.`;

// The price of the linked floor plan now, beside the value of the deal, which it never changes.
export function priceOfToday({
  linked_development: linked,
  value_cents,
}: Pick<components["schemas"]["DealDto"], "linked_development" | "value_cents">) {
  const price = linked?.current_price;
  if (!price) return;
  const { ends_on, price_cents, state } = price;
  if (state === "expired") return `Na última tabela: ${reais(price_cents)}${ends_on ? `, vencida em ${formatDay(ends_on)}` : ""}.`;
  if (price_cents !== value_cents) return `Na tabela atual: ${reais(price_cents)}.`;
}

// The title stays in the deal and in Financeiro after a customer is erased.
export const titleHelp = (isInDevelopment: boolean) =>
  `${isInDevelopment ? unitInDescription : "Exemplo: Apartamento de 3 quartos, Setor Bueno."} Não escreva nome de pessoa: este texto também aparece no Financeiro.`;

export const valueNotFilled = ({ expired_on, price_cents }: PlanPrice) =>
  expired_on &&
  `O valor não foi preenchido: a tabela venceu em ${formatDay(expired_on)}. O último preço era ${reais(price_cents)}.`;
