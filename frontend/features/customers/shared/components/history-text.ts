import { formatMoney } from "@/components/shared/money";
import type { components } from "@/lib/api/schema";
import { contactAssigned, contactEdited, contactMerged, dealEdited } from "./changed-fields";

export const partyRoleLabels = { buyer: "Comprador", co_buyer: "Outro comprador", seller: "Vendedor" };
export type PartyRole = keyof typeof partyRoleLabels;
const rentalRoleLabels: typeof partyRoleLabels = { buyer: "Inquilino", co_buyer: "Outro inquilino", seller: "Proprietário" };

export const lossReasonLabels = {
  price: "Preço",
  credit_denied: "Crédito não aprovado",
  bought_elsewhere: "Comprou com outra pessoa",
  gave_up: "Desistiu",
  no_answer: "Sem resposta",
  other: "Outro",
};

export type OfFunnel = { funnel?: components["schemas"]["FunnelKindDto"] | null };
export const isRental = ({ funnel }: OfFunnel) => funnel === "rent";
export const roleLabelsOf = (deal: OfFunnel) => (isRental(deal) ? rentalRoleLabels : partyRoleLabels);
export const lossReasonsOf = (deal: OfFunnel): typeof lossReasonLabels =>
  isRental(deal) ? { ...lossReasonLabels, bought_elsewhere: "Alugou com outra pessoa" } : lossReasonLabels;

type Ownership = components["schemas"]["OwnershipDto"];
type RequestStatus = components["schemas"]["RequestStatusDto"];
type ProposalAnswer = components["schemas"]["ProposalAnswerDto"];

const newOwner: Record<Ownership, string> = { agency: "a imobiliária", broker: "o responsável" };
const requestStatus: Record<RequestStatus, string> = {
  open: "aberto",
  accepted: "aceito",
  refused: "recusado",
  cancelled: "cancelado",
};
const proposalAnswer: Record<ProposalAnswer, string> = {
  accepted: "aceita",
  refused: "recusada",
  withdrawn: "retirada",
  open: "voltou a ficar aberta",
};

export type HistoryChange =
  | { kind: "deal_created" }
  | { kind: "stage_changed"; from: string; to: string }
  | { kind: "value_changed"; from: number | null; to: number | null }
  | { kind: "assignee_added" | "assignee_removed"; name: string }
  | { kind: "party_added" | "party_removed"; name: string; role: PartyRole }
  | { kind: "party_role_changed"; name: string; from: PartyRole; to: PartyRole }
  | { kind: "deal_closed" }
  | { kind: "deal_lost"; reason?: keyof typeof lossReasonLabels | null; text?: string | null }
  | { kind: "deal_reopened"; reason?: string | null }
  | { kind: "ownership_requested"; to: Ownership }
  | { kind: "ownership_answered"; to: Ownership; status: RequestStatus }
  | { kind: "proposal_answered"; status?: ProposalAnswer | null; amount_cents?: number | null }
  | { kind: "contact_edited" | "deal_edited"; fields: string[] }
  | { kind: "contact_merged" | "contact_assigned" | "referral_changed" | "referral_removed" };

export const reais = (cents: number) => `R$ ${formatMoney(cents)}`;
const optionalReais = (cents: number | null) => (cents === null ? "Não informado" : reais(cents));

export function historyText(change: HistoryChange, funnel: OfFunnel = {}) {
  const roles = roleLabelsOf(funnel);
  switch (change.kind) {
    case "deal_created":
      return "Negócio criado";
    case "stage_changed":
      return `Etapa: ${change.from} → ${change.to}`;
    case "value_changed":
      return `Valor: ${optionalReais(change.from)} → ${optionalReais(change.to)}`;
    case "assignee_added":
      return `Responsável adicionado: ${change.name}`;
    case "assignee_removed":
      return `Responsável removido: ${change.name}`;
    case "party_added":
      return `Participante adicionado: ${change.name} (${roles[change.role]})`;
    case "party_removed":
      return `Participante removido: ${change.name} (${roles[change.role]})`;
    case "party_role_changed":
      return `Papel de ${change.name}: ${roles[change.from]} → ${roles[change.to]}`;
    case "deal_closed":
      return isRental(funnel) ? "Negócio marcado como alugado" : "Negócio fechado";
    case "deal_lost": {
      const reason = change.text || (change.reason && lossReasonsOf(funnel)[change.reason]);
      return reason ? `Negócio perdido: ${reason}` : "Negócio perdido";
    }
    case "deal_reopened":
      return change.reason ? `Negócio reaberto: ${change.reason}` : "Negócio reaberto";
    case "ownership_requested":
      return `Pedido para passar o cliente para ${newOwner[change.to]}`;
    case "ownership_answered":
      return `Pedido para passar o cliente para ${newOwner[change.to]}: ${requestStatus[change.status]}`;
    case "contact_edited":
      return contactEdited(change.fields);
    case "contact_merged":
      return contactMerged;
    case "contact_assigned":
      return contactAssigned;
    case "referral_changed":
      return "Quem indicou este cliente mudou";
    case "referral_removed":
      return "Indicação removida";
    case "proposal_answered": {
      if (!change.status) return "Proposta respondida";
      const amount = typeof change.amount_cents === "number" ? ` de ${reais(change.amount_cents)}` : "";
      return `Proposta${amount}: ${proposalAnswer[change.status]}`;
    }
    case "deal_edited":
      return dealEdited(change.fields);
  }
}
