import { shownDate } from "../shared/periods";
import type { Commission } from "./api/commissions";

const namesOf = ({ deal }: Commission) => [deal.property_title, deal.buyer_name].filter(Boolean);

export function dealName(commission: Commission) {
  return namesOf(commission).join(" · ") || `Negócio fechado em ${shownDate(commission.closed_on)}`;
}

export function closedOnText(commission: Commission) {
  return namesOf(commission).length > 0 ? `Fechado em ${shownDate(commission.closed_on)}` : undefined;
}

export const shownPercentage = (percentage: string) =>
  `${Number(percentage).toLocaleString("pt-BR", { maximumFractionDigits: 4 })}%`;

export function receivedText({ entries: { settled_count, pending_count } }: Commission) {
  const total = settled_count + pending_count;
  if (total === 0) return "Todos os lançamentos foram cancelados ou excluídos.";
  return `${settled_count} de ${total} ${total === 1 ? "recebida" : "recebidas"}`;
}

export function confirmationText({ status }: Commission) {
  if (status === "reopened") return "O negócio foi reaberto, e os lançamentos desta comissão passaram para Cancelado.";
  if (status === "issue") return "Comissão confirmada, mas o negócio foi reaberto depois. Veja em Pendências.";
  return "Comissão confirmada.";
}
