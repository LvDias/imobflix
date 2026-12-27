import type { components } from "@/lib/api/schema";
import { formatDay } from "./dates";
import { reais } from "./history-text";

export type ProposalState = components["schemas"]["ProposalDto"];

const states: Record<ProposalState["status"], string> = {
  open: "Aberta",
  expired: "Prazo vencido",
  accepted: "Aceita",
  refused: "Recusada",
  withdrawn: "Retirada",
  countered: "Teve contraproposta",
};

export function proposalTitle({ made_by, answers_id }: ProposalState, amountCents: number | null | undefined, isRental = false) {
  const side = made_by === "buyer" ? (isRental ? "do inquilino" : "do comprador") : "do proprietário";
  const amount = typeof amountCents === "number" ? `: ${reais(amountCents)}` : "";
  return `${answers_id ? "Contraproposta" : "Proposta"} ${side}${amount}`;
}

export function proposalState({ status, valid_until }: ProposalState) {
  if (!valid_until) return states[status];
  if (status === "open") return `${states.open}. Prazo: até ${formatDay(valid_until)}`;
  return status === "expired" ? `${states.expired} em ${formatDay(valid_until)}` : states[status];
}
