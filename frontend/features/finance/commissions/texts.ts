import { formatMoney } from "@/components/shared/money";
import { shownDate } from "../shared/periods";
import type { Commission, Confirmation } from "./api/commissions";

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

export const confirmed = "Comissão confirmada. Quando receber, marque como efetivado em Lançamentos.";

// For who already left the form: no value, day or description.
export const similarIncomeAsked =
  "A comissão não foi confirmada: o livro já tem uma receita parecida. Revise a comissão para conferir.";

export function confirmationText({ status, amount, book }: Commission, asked: Confirmation) {
  if (status === "reopened") return "O negócio foi reaberto, e os lançamentos desta comissão passaram para Cancelado.";
  if (status === "issue") return "Comissão confirmada, mas o negócio foi reaberto depois. Veja em Pendências.";
  if (amount && book && (amount !== asked.amount || book.id !== asked.book)) {
    return `Esta comissão já estava confirmada, com R$\u00a0${formatMoney(amount)} no livro ${book.name}. Vale o que já estava gravado.`;
  }
  return confirmed;
}
