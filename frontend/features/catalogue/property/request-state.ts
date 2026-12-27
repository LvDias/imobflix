import { businessDate, formatDay } from "@/components/shared/business-date";
import { dayOf } from "../shared/text";
import type { Offer } from "./api/use-offer";

type RequestState = { kind: "none" | "open" | "released" | "closed"; text: string; canAsk: boolean };

const lateRequest = "Seu pedido venceu sem resposta.";

// What the screen says of the request of the account. Never why it was cancelled or ended: it may be about the owner.
export function requestState({ captor, request }: Pick<Offer, "captor" | "request">): RequestState {
  if (!request || request.status === "withdrawn") {
    return { kind: "none", text: `Você vê só o bairro. Peça o endereço a ${captor.professional_name} quando precisar.`, canAsk: true };
  }
  const { answered_at, asked_at, can_ask_again_on, end_cause, ended_at, expires_at, released_until, status } = request;
  const closed = (text: string, canAsk = true): RequestState => ({ kind: "closed", text, canAsk });
  const today = businessDate();
  const isOver = Boolean(released_until && released_until < today);
  switch (status) {
    case "open":
      // The routine that closes it comes a few minutes later.
      if (new Date(expires_at) <= new Date()) return closed(lateRequest);
      return { kind: "open", text: `Pedido enviado em ${dayOf(asked_at)}. Vale até ${dayOf(expires_at)}.`, canAsk: false };
    case "released":
      if (released_until && !isOver) {
        return { kind: "released", text: `Endereço liberado para você até ${formatDay(released_until)}.`, canAsk: false };
      }
      break;
    case "refused": {
      const text = `Não liberado${answered_at ? ` em ${dayOf(answered_at)}` : ""}.`;
      if (!can_ask_again_on || can_ask_again_on <= today) return closed(text);
      return closed(`${text} Você pode pedir de novo a partir de ${formatDay(can_ask_again_on)}.`, false);
    }
    case "cancelled":
      if (end_cause === "date") return closed(lateRequest);
  }
  if (end_cause === "restore") {
    return closed("O Imobflix voltou a uma cópia de segurança e encerrou os pedidos e os acessos.");
  }
  if (status === "cancelled") return closed(`Seu pedido foi cancelado${ended_at ? ` em ${dayOf(ended_at)}` : ""}.`);
  const last = isOver && released_until ? formatDay(released_until) : ended_at && dayOf(ended_at);
  return closed(`Seu acesso ao endereço terminou${last ? ` em ${last}` : ""}.`);
}
