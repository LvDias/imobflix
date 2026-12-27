import { businessDate } from "@/components/shared/business-date";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { isStale } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { brandName } from "@/lib/brand";
import { dayOf as dayOfInstant } from "../../shared/text";
import type { ReceivedRequest, SentRequest } from "../api/use-requests";

type Schemas = components["schemas"];
type Dates = Pick<ReceivedRequest, "status" | "end_cause" | "ended_at" | "expires_at" | "released_until">;

export const changedText = "Este pedido mudou. Veja a situação de agora.";
// Answered, withdrawn or ended by somebody else, or by its date.
export const hasChanged = (error: unknown) =>
  error instanceof Error && (isStale(error) || (error instanceof ApiError && error.status === 404));

export const receivedReasons: Record<Schemas["AddressRequestReasonDto"], string> = {
  customer: "Tem um cliente interessado",
  visit: "Quer marcar uma visita",
  evaluation: "Quer conhecer o imóvel antes de oferecer",
};

const dayOf = (instant: string | null | undefined) => (instant ? dayOfInstant(instant) : "");

export function momentOf(instant: string) {
  const { date, time } = localDateTime(instant);
  return `${formatDay(date)}, ${time}`;
}

export type Stage = Schemas["AddressRequestStatusDto"] | "expired";

// The routine that writes what the date ended comes some minutes later, and the page may be open for days.
export function stageOf({ status, end_cause, expires_at, released_until }: Dates): Stage {
  if (status === "open" && new Date(expires_at) <= new Date()) return "expired";
  if (status === "released" && released_until && released_until < businessDate()) return "ended";
  return status === "cancelled" && end_cause === "date" ? "expired" : status;
}

// The same routine may write the end after midnight: the day that counts is the last one that it opened.
const endedOn = ({ status, end_cause, ended_at, released_until }: Dates) =>
  released_until && (status === "released" || end_cause === "date") ? formatDay(released_until) : dayOf(ended_at);

const causes: Partial<Record<Schemas["AddressRequestEndCauseDto"], string>> = {
  offer_closed: "o imóvel saiu do catálogo",
  authorization_or_owner: "a autorização ou o proprietário mudou",
  address: "o endereço do imóvel mudou",
  audience: "você tirou este corretor de Quem vê",
  participation: "uma das contas deixou de participar do catálogo",
};

export function receivedText(request: ReceivedRequest) {
  const stage = stageOf(request);
  const { answered_at, end_cause, expires_at, released_until } = request;
  if (stage === "open") return `Esperando a sua resposta até ${dayOf(expires_at)}`;
  if (stage === "released") return `Liberado até ${formatDay(released_until ?? "")}`;
  if (stage === "refused") return `Você não liberou em ${dayOf(answered_at)}`;
  if (stage === "expired") return `Venceu sem resposta em ${dayOf(expires_at)}`;
  if (stage === "withdrawn") return "Retirado por quem pediu";
  const what = stage === "ended" ? "Acesso encerrado" : "Cancelado";
  if (end_cause === "restore") return `${what}: o ${brandName} voltou a uma cópia de segurança`;
  const cause = end_cause && causes[end_cause];
  return `${what} em ${endedOn(request)}${cause ? `: ${cause}` : ""}`;
}

export function sentText(request: SentRequest) {
  const stage = stageOf(request);
  const { answered_at, asked_at, can_ask_again_on, end_cause, expires_at, released_until } = request;
  if (stage === "open") return `Pedido enviado em ${dayOf(asked_at)}. Vale até ${dayOf(expires_at)}.`;
  if (stage === "released") return `Endereço liberado para você até ${formatDay(released_until ?? "")}.`;
  if (stage === "refused") {
    const again = can_ask_again_on ? ` Você pode pedir de novo a partir de ${formatDay(can_ask_again_on)}.` : "";
    return `Não liberado em ${dayOf(answered_at)}.${again}`;
  }
  if (stage === "expired") return "Seu pedido venceu sem resposta.";
  if (stage === "withdrawn") return "Você retirou este pedido.";
  if (end_cause === "restore") {
    const what = stage === "ended" ? "encerrou os acessos" : "cancelou os pedidos";
    return `O ${brandName} voltou a uma cópia de segurança e ${what}. Se ainda precisar, peça de novo.`;
  }
  return stage === "ended"
    ? `Seu acesso ao endereço terminou em ${endedOn(request)}.`
    : `Seu pedido foi cancelado em ${endedOn(request)}.`;
}
