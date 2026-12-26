import { erasedItem } from "@/features/customers/shared/components/erasure-status";
import { formatDay } from "@/features/customers/shared/components/dates";
import type { CustomerRequest } from "../api/use-record";

export const unsureAnswer = "Não deu para confirmar se a resposta foi enviada. Confira no pedido antes de tentar de novo.";

// Of who has to accept the new terms. `returnTo` is the page that the person wanted, for after the acceptance.
export const requestsToAnswerPath = (returnTo: string, more: Record<string, string> = {}) => {
  const params = new URLSearchParams({ ...(returnTo !== "/" && { voltar: returnTo }), ...more });
  return params.size > 0 ? `/novos-termos/pedidos?${params}` : "/novos-termos/pedidos";
};

// The customer is in the account of this person, which is closed until the new terms are accepted.
export function arrivedBeforeTerms(request: CustomerRequest) {
  if (request.kind === "correction") {
    return "Para corrigir o cadastro, é preciso aceitar os novos Termos. “Já resolvi” só registra a resposta.";
  }
  return isOneItem(request)
    ? "Para apagar este dado no cadastro, é preciso aceitar os novos Termos. “Já apaguei” só registra a resposta."
    : "Para apagar os dados, é preciso aceitar os novos Termos e usar Anonimizar no cadastro. Antes de aceitar, você só pode contestar.";
}

export const requestHeadingId = (id: string) => `pedido-de-cliente-${id}`;

export const isOneItem = ({ block, document_kind }: CustomerRequest) => Boolean(block || document_kind);
// Still in the agency, which reads the answer.
export const isInAgency = ({ is_held, was_removed }: CustomerRequest) => is_held || was_removed;

// "os dados", or the only item that was asked for.
export const whatIsErased = (request: CustomerRequest) =>
  isOneItem(request)
    ? erasedItem({ block: request.block, document_kind: request.document_kind, document_id: request.document_kind })
    : "os dados";

type Waiting = Pick<CustomerRequest, "kept_until" | "waits_for_rental">;

// What a rental still keeps after the answer. Undefined when nothing does.
export function stillKept({ kept_until, waits_for_rental }: Waiting) {
  if (waits_for_rental) return "Por causa de uma locação em vigor, os dados só podem ser apagados depois que ela acabar.";
  if (kept_until) {
    return `Por causa de uma locação encerrada, os dados ficam guardados até ${formatDay(kept_until)} e depois são apagados.`;
  }
}

export function answerSent({ kept_until, waits_for_rental }: Waiting) {
  if (waits_for_rental) return "Resposta enviada. Os dados são apagados depois que a locação acabar.";
  if (kept_until) return `Resposta enviada. Os dados ficam guardados até ${formatDay(kept_until)}.`;
}

// Once it is answered, the API no longer says who asked.
export const whoAsked = ({ customer_name }: CustomerRequest) => customer_name ?? "um cliente";
