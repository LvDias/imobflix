import Link from "next/link";
import type { OwnerNotice } from "../api/use-owner-notices";
import { contactAssigned, contactEdited, contactMerged, dealEdited } from "./changed-fields";
import { formatDay, localDateTime } from "./dates";

const request = "Pedido para mudar quem trouxe o cliente";
const erasure = "Pedido para apagar dados do cliente";
const sentences: Record<OwnerNotice["kind"], string | ((fields: string[]) => string)> = {
  contact_edited: contactEdited,
  contact_merged: contactMerged,
  contact_assigned: contactAssigned,
  contact_exported: "Dados do cliente exportados",
  deal_edited: dealEdited,
  deal_moved: "Negócio mudou de etapa",
  deal_closed: "Negócio fechado",
  deal_lost: "Negócio perdido",
  deal_reopened: "Negócio reaberto",
  request_opened: request,
  request_accepted: `${request}: aceito`,
  request_refused: `${request}: recusado`,
  request_cancelled: `${request}: cancelado`,
  erasure_requested: erasure,
  erasure_contested: `${erasure}: contestado`,
  erasure_attached: "Pedido escrito anexado ao pedido para apagar dados",
  erasure_cancelled: `${erasure}: cancelado`,
  erasure_applied: "Dados do cliente apagados",
  erasure_fallen: `${erasure}: encerrado sem o documento`,
  erasure_term_ending: "O prazo para anexar o pedido escrito está acabando",
  erasure_question: "Um pedido para apagar dados espera resposta",
  erasure_retained: "Pedido para apagar dados: guardado por um negócio fechado",
  customer_request: "Pedido de cliente registrado por um corretor que saiu",
};

export function noticeTitle({ kind, about }: OwnerNotice) {
  // A page older than the server may not know the kind.
  const sentence = sentences[kind] ?? "Mudança em um cliente seu";
  return typeof sentence === "string" ? sentence : sentence(about?.fields ?? []);
}

export function noticeMoment({ occurred_at }: OwnerNotice) {
  const { date, time } = localDateTime(occurred_at);
  return `${formatDay(date)} ${time}`;
}

export function NoticeCustomer({ notice: { kind, about } }: { notice: OwnerNotice }) {
  // The customer may have left, and the list says who it is.
  if (kind === "customer_request") {
    return (
      <Link
        href="/configuracoes/membros/saidas"
        className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
      >
        Ver pedidos de clientes
      </Link>
    );
  }
  // The record may no longer exist.
  if (!about && kind === "erasure_applied") return null;
  if (!about) return <span className="text-muted-foreground">Cliente que você não atende mais</span>;
  if (about.is_contact_removed) return <span className="wrap-anywhere">{about.contact_name}</span>;
  const isAboutWho = kind === "contact_assigned" || kind.startsWith("request_");
  return (
    <Link
      href={`/clientes/${about.contact_id}${isAboutWho ? "#atendimento" : ""}`}
      className="inline-flex min-h-11 items-center text-primary underline wrap-anywhere md:min-h-0"
    >
      {about.contact_name}
    </Link>
  );
}
