"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useErasures } from "@/features/customers/shared/api/use-erasures";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useBrokerRequests, type BrokerRequest } from "../api/use-record";
import { BrokerRequestSheet, type BrokerRequestAction } from "./broker-request-sheet";
import { copyErased } from "./departure-texts";
import { Section } from "./held-deals";
import { titleRef } from "./title-ref";
import { useFocusWhenAnswered } from "./use-focus-when-answered";

const buttonClass = "h-11 w-full md:h-9 md:w-auto";
const linkClass = "inline-flex min-h-11 items-center text-primary underline md:min-h-0";
type Acting = { action: BrokerRequestAction; request: BrokerRequest };

// What people who left recorded that a customer asked for. The agency decides, and its silence erases nothing.
export function BrokerRequests() {
  const query = useBrokerRequests(true);
  const { sheet, show, landOn } = useSheet(titleRef);
  const [acting, setActing] = useState<Acting>();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const rows = query.data ?? [];
  // An answered request leaves the list, and the section goes with the last one.
  const landing = {
    get current() {
      return headingRef.current ?? titleRef.current;
    },
  };
  const waitForAnswer = useFocusWhenAnswered(!rows.some(({ id }) => id === acting?.request.id), landing);
  if (rows.length === 0 && !query.isError && !sheet.open) return null;
  return (
    <Section title="Pedidos de clientes" ref={headingRef}>
      <p className="text-sm">
        Quem saiu registrou que estes clientes pediram para corrigir ou apagar os dados. Enquanto ninguém responder, nada é
        apagado. Quem saiu não vê a resposta.
      </p>
      {query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void query.refetch();
          }}
        >
          Não foi possível {query.data ? "atualizar" : "carregar"} os pedidos de clientes.
        </LoadFailure>
      )}
      {rows.length > 0 && (
        <Card className="py-0">
          <ul className="divide-y px-4">
            {rows.map((request) => (
              <Item
                key={request.id}
                request={request}
                onAct={(action, opener) => {
                  setActing({ action, request });
                  show(opener);
                }}
              />
            ))}
          </ul>
        </Card>
      )}
      {acting && (
        <BrokerRequestSheet
          key={`${acting.request.id}-${acting.action}`}
          action={acting.action}
          request={rows.find(({ id }) => id === acting.request.id) ?? acting.request}
          isOver={query.isSuccess && !rows.some(({ id }) => id === acting.request.id)}
          isListUnread={query.isError}
          waitForAnswer={waitForAnswer}
          sheet={sheet}
          onDone={() => {
            landOn(() => landing.current);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </Section>
  );
}

const places: Record<BrokerRequest["place"], string> = {
  left: "Este cliente saiu com o corretor. Aqui ficou só uma cópia.",
  held: "Este cliente ainda está num negócio retido.",
  removed: "O corretor tinha removido este cliente.",
};

// With a request already open, Clientes removidos has no button for this customer.
function RemovedCustomer({ contactId, isErasure }: { contactId: string; isErasure: boolean }) {
  const { data, isPending, isEnabled } = useErasures({ status: "open", contact_id: contactId });
  if (isEnabled && isPending) return null;
  const hasOpenRequest = data?.data.some(({ block, document_id }) => !block && !document_id);
  if (isErasure && hasOpenRequest) {
    return (
      <p>
        Já existe um pedido aberto para este cliente. Acompanhe em{" "}
        <Link href="/clientes/apagamentos" className="text-primary underline">
          Pedidos para apagar dados
        </Link>
        .
      </p>
    );
  }
  return (
    <>
      {isErasure && <p>Para atender, apague em Clientes removidos. Este pedido se encerra sozinho.</p>}
      <Link href="/clientes/removidos" className={linkClass}>
        Abrir Clientes removidos
      </Link>
    </>
  );
}

function Item({
  request,
  onAct,
}: {
  request: BrokerRequest;
  onAct: (action: BrokerRequestAction, opener: HTMLElement) => void;
}) {
  const { kind, customer_name, broker_name, left_on, recorded_on, place, note, is_late, contact_id, is_copy_erased } = request;
  const isErasure = kind === "erasure";
  const button = (action: BrokerRequestAction, label: string, variant?: "outline") => (
    <Button
      variant={variant}
      className={buttonClass}
      aria-label={`${label}: pedido de ${customer_name}`}
      onClick={({ currentTarget }) => onAct(action, currentTarget)}
    >
      {label}
    </Button>
  );
  return (
    <li className="space-y-3 py-4 text-sm wrap-anywhere">
      <div className="space-y-1">
        <h3 className="flex flex-wrap items-center gap-x-2 gap-y-1 font-semibold">
          Pedido para {isErasure ? "apagar os" : "corrigir"} dados de {customer_name}
          {is_late && (
            <>
              <span className="sr-only">,</span>{" "}
              <StatusBadge status={{ label: "Atrasado", icon: TriangleAlert, tone: "warning" }} />
            </>
          )}
        </h3>
        <p>
          Registrado por {broker_name ?? "um corretor"} em {formatDay(recorded_on)}. Saiu da imobiliária em{" "}
          {formatDay(left_on)}.
        </p>
        <p>{is_copy_erased ? copyErased : places[place]}</p>
        {note && <p className="whitespace-pre-line">O que corrigir: {note}</p>}
      </div>
      {place === "held" && (
        <Link href={`/clientes/${contact_id}`} className={linkClass}>
          Abrir cadastro
        </Link>
      )}
      {place === "removed" && <RemovedCustomer contactId={contact_id} isErasure={isErasure} />}
      <div className="flex flex-col gap-2 md:flex-row">
        {!isErasure && button("solve", "Já resolvi")}
        {isErasure && place !== "removed" && button("erase", "Apagar dados")}
        {isErasure && button("refuse", "Recusar", "outline")}
      </div>
    </li>
  );
}
