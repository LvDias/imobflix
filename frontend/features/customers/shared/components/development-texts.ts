import { formatDay } from "./dates";
import { reais } from "./history-text";
import type { PlanPrice } from "./property-slots";

export const developmentPath = (id: string) => `/imoveis/empreendimentos/${id}`;
export const noPlan = "Planta não escolhida";
export const removedPlan = "Planta removida";
export const unavailablePlan = "Esta planta está marcada como Indisponível. Confirme com a construtora.";
export const unitInDescription = "Escreva o número da unidade na descrição, não no título.";

export const valueNotFilled = ({ expired_on, price_cents }: PlanPrice) =>
  expired_on &&
  `O valor não foi preenchido: a tabela venceu em ${formatDay(expired_on)}. O último preço era ${reais(price_cents)}.`;
