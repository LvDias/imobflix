import { formatMoney } from "@/components/shared/money";
import { shownDate } from "../shared/periods";
import type { Commission, Confirmation, Partner, SimilarIncome } from "./api/commissions";

const namesOf = ({ deal }: Commission) => [deal.property_title, deal.buyer_name].filter(Boolean);

export function dealName(commission: Commission) {
  return namesOf(commission).join(" · ") || `Negócio fechado em ${shownDate(commission.closed_on)}`;
}

// Of a deal that was reopened, also after the pending matter was marked as resolved: then it is not in Pendências any more.
export const closedAgain =
  "Este negócio foi reaberto, e a comissão de antes ainda está no livro. Confira em Lançamentos e confirme aqui só o que falta receber.";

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

// A tax, a split or a changed installment. What still waits is not a difference: "1 de 3 recebidas" says it.
export const cameDifferent = ({ amount, entries: { pending, received, settled_count } }: Commission) =>
  typeof amount === "number" && settled_count > 0 && received + pending !== amount;

export function passingText({ status, date }: Partner) {
  if (status === "settled") return `Repassado em ${shownDate(date)}`;
  return status === "pending" ? `A repassar, previsto para ${shownDate(date)}` : "Repasse cancelado";
}

export const removalOfPartner = {
  label: "Tirar parceiro",
  title: "Tirar o parceiro desta comissão?",
  description: "O gasto do repasse sai do livro, e o nome e o CRECI do parceiro são apagados.",
  confirmLabel: "Tirar parceiro",
  done: "Parceiro retirado.",
};

export const confirmed = "Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado.";

// The person removed an equal income, which had come in: the installment still waits. It says only what the person typed, and
// the day only when it is the one of that income.
export function leftToSettleText({ amount, date, parts }: Confirmation, income: SimilarIncome) {
  const typed = parts ?? [{ amount, date }];
  const sameDay = typed.find((part) => part.date === income.date);
  const part = sameDay ?? typed.find((part) => part.amount === income.amount);
  const which = part ? ` de R$\u00a0${formatMoney(part.amount)}` : "";
  const day = sameDay ? `, com a data ${shownDate(income.date)}` : "";
  return `Comissão confirmada. Agora, em Lançamentos, toque em Marcar como efetivado na parcela${which}${day}.`;
}

// For who already left the form: no value, day or description.
export const similarIncomeAsked =
  "A comissão não foi confirmada: o livro já tem uma receita parecida. Revise a comissão para conferir.";

export function confirmationText({ status, amount, book, entries }: Commission, asked: Confirmation) {
  if (status === "reopened") return "O negócio foi reaberto, e os lançamentos desta comissão passaram para Cancelado.";
  if (status === "issue") return "Comissão confirmada, mas o negócio foi reaberto depois. Veja em Pendências.";
  if (amount && book && (amount !== asked.amount || book.id !== asked.book)) {
    return `Esta comissão já estava confirmada, com R$\u00a0${formatMoney(amount)} no livro ${book.name}. Vale o que já estava gravado.`;
  }
  // Without `parts` it is a single payment.
  if (book && entries.settled_count + entries.pending_count !== (asked.parts?.length ?? 1)) {
    return `Esta comissão já estava confirmada, com outra divisão em parcelas, no livro ${book.name}. Vale o que já estava gravado: confira em Lançamentos.`;
  }
  return confirmed;
}
