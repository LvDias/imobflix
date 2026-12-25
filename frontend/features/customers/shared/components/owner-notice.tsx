import Link from "next/link";
import type { OwnerNotice } from "../api/use-owner-notices";
import { contactAssigned, contactEdited, contactMerged, dealEdited, withNames } from "./changed-fields";
import { formatDay, localDateTime } from "./dates";

const request = "Pedido para mudar quem trouxe o cliente";
const erasure = "Pedido para apagar dados do cliente";
const sectionNames: Record<NonNullable<OwnerNotice["property"]>["sections"][number], string> = {
  data: "dados",
  price: "preço",
  registry_number: "matrícula",
  photos: "fotos",
  files: "arquivos",
  authorization: "autorização",
  rental: "locação",
};
const propertyEdited = (sections: string[]) => withNames("Imóvel alterado", sections, sectionNames);
const sentences: Record<OwnerNotice["kind"], string | ((changed: string[]) => string)> = {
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
  erasure_retained: "Pedido para apagar dados: guardado por enquanto",
  erasure_items: "O que será apagado mudou. Confira para continuar.",
  customer_request: "Pedido de cliente registrado por um corretor que saiu",
  property_edited: propertyEdited,
  property_status_changed: "Situação do imóvel alterada",
};

export function noticeTitle({ kind, about, property }: OwnerNotice) {
  // A page older than the server may not know the kind.
  const sentence = sentences[kind] ?? (property ? "Mudança em um imóvel seu" : "Mudança em um cliente seu");
  return typeof sentence === "string" ? sentence : sentence(property?.sections ?? about?.fields ?? []);
}

export function noticeMoment({ occurred_at }: OwnerNotice) {
  const { date, time } = localDateTime(occurred_at);
  return `${formatDay(date)} ${time}`;
}

// The customer or the property.
export function NoticeSubject({ notice: { kind, about, property, waits_in_departures } }: { notice: OwnerNotice }) {
  if (property) {
    const name = `${property.code} · ${property.title}`;
    if (property.is_property_removed) return <span className="wrap-anywhere">{name}</span>;
    return (
      <Link
        href={`/imoveis/${property.property_id}`}
        className="inline-flex min-h-11 items-center text-primary underline wrap-anywhere md:min-h-0"
      >
        {name}
      </Link>
    );
  }
  if (kind.startsWith("property_")) {
    return <span className="text-muted-foreground">Imóvel que não está mais disponível para você</span>;
  }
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
  // The customer left: the request is in no other list, and the record is not where to answer.
  if (waits_in_departures) {
    return (
      <span className="flex flex-col gap-x-4 gap-y-1 lg:flex-row lg:flex-wrap">
        <span className="wrap-anywhere">{about?.contact_name ?? "Cliente que saiu com um corretor"}</span>
        <Link
          href="/configuracoes/membros/saidas"
          className="inline-flex min-h-11 items-center text-primary underline md:min-h-0"
        >
          Ver em Quem saiu
        </Link>
      </span>
    );
  }
  // The record may no longer exist. Who reads erasure_items manages the account, and nobody is out of their sight.
  if (!about && (kind === "erasure_applied" || kind === "erasure_items")) return null;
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
