"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { MapPin } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { isFocusAround } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { Pagination } from "@/components/shared/pagination";
import { RadioField } from "@/components/shared/radio-field";
import { RecordBlock } from "@/components/shared/record-block";
import { shownElement, shownTitle } from "@/components/shared/shown-element";
import { useSheet } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import type { components } from "@/lib/api/schema";
import { useCatalogueAccess, useCatalogueNotices } from "../../shared/api/use-catalogue";
import { requestsPerPage, useReceivedRequests, useSentRequests, type ReceivedRequest, type Situation } from "../api/use-requests";
import { cardId, nextWaiting } from "./next-card";
import { ReceivedCard } from "./received-card";
import { ReleaseSheet } from "./release-sheet";
import { SentCard } from "./sent-card";
import { useRequestAction } from "./use-request-action";

const sides = ["recebidos", "enviados"] as const;
const slugs = ["esperando", "liberados", "encerrados", "todos"] as const;
const situations: Record<(typeof slugs)[number], { situation: Situation; label: string }> = {
  esperando: { situation: "open", label: "Esperando resposta" },
  liberados: { situation: "released", label: "Liberados" },
  encerrados: { situation: "closed", label: "Encerrados" },
  todos: { situation: "all", label: "Todos" },
};

function useRequestAddress() {
  const [address, setAddress] = useQueryStates({
    ver: parseAsStringLiteral(sides).withDefault("recebidos"),
    situacao: parseAsStringLiteral(slugs),
    pagina: parseAsString,
  });
  const page = /^[1-9]\d{0,5}$/.test(address.pagina ?? "") ? Number(address.pagina) : 1;
  return {
    side: address.ver,
    chosen: address.situacao && situations[address.situacao].situation,
    page,
    show: (ver: (typeof sides)[number]) => void setAddress({ ver, situacao: null, pagina: null }),
    choose: (situacao: (typeof slugs)[number]) => void setAddress({ situacao, pagina: null }),
    turnTo: (next: number, history: "push" | "replace") =>
      void setAddress({ pagina: next === 1 ? null : String(next) }, { history }),
  };
}
type RequestAddress = ReturnType<typeof useRequestAddress>;

export function RequestsPage() {
  const { canWrite } = useCatalogueAccess();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const landedRef = useRef("");
  const address = useRequestAddress();
  const waiting = useCatalogueNotices(canWrite).data?.waiting_requests ?? 0;
  return (
    <section aria-labelledby="pedidos-de-endereco" className="space-y-4">
      <h3 id="pedidos-de-endereco" ref={headingRef} tabIndex={-1} className="text-lg font-semibold">
        Pedidos de endereço
      </h3>
      {canWrite ? (
        <>
          <RadioField
            legend="Quais pedidos"
            hidesLegend
            value={address.side}
            onValueChange={(side) => address.show(side === "enviados" ? "enviados" : "recebidos")}
            options={[
              { value: "recebidos", label: waiting > 0 ? `Recebidos, ${waiting} esperando` : "Recebidos" },
              { value: "enviados", label: "Enviados" },
            ]}
            className="flex flex-wrap gap-x-6 gap-y-0"
          />
          {address.side === "recebidos" ? (
            <Received address={address} headingRef={headingRef} landedRef={landedRef} />
          ) : (
            <Sent address={address} headingRef={headingRef} landedRef={landedRef} />
          )}
        </>
      ) : (
        <p className="text-sm">Só o titular ou um administrador da sua conta cuida dos pedidos de endereço.</p>
      )}
    </section>
  );
}

type SideProps = {
  address: RequestAddress;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  landedRef: React.RefObject<string>;
};

function Received({ address, headingRef, landedRef }: SideProps) {
  const query = useReceivedRequests(address.chosen, address.page);
  const { act, isBusy } = useRequestAction(headingRef);
  const { sheet, show, landOn } = useSheet(headingRef);
  // As it was when the sheet opened: a reading behind it must not change what the person answers.
  const [releasing, setReleasing] = useState<ReceivedRequest>();
  return (
    <>
      <RequestList
        query={query}
        address={address}
        headingRef={headingRef}
        landedRef={landedRef}
        empty={
          <EmptyState
            icon={MapPin}
            title="Nenhum pedido recebido"
            description="Quando um corretor pedir o endereço de um imóvel seu, aparece aqui e no Início."
          />
        }
      >
        {(request) => (
          <ReceivedCard
            key={request.id}
            request={request}
            act={act}
            isBusy={isBusy}
            headingRef={headingRef}
            onRelease={(opener) => {
              setReleasing(request);
              show(opener);
            }}
          />
        )}
      </RequestList>
      {releasing?.property_id && (
        <ReleaseSheet
          key={`${releasing.id} ${releasing.version}`}
          request={releasing}
          propertyId={releasing.property_id}
          sheet={sheet}
          nextCard={() => nextWaiting(document.getElementById(cardId(releasing.id)))}
          onDone={(next) => {
            landOn(next);
            sheet.onOpenChange(false);
          }}
        />
      )}
    </>
  );
}

function Sent({ address, headingRef, landedRef }: SideProps) {
  const query = useSentRequests(address.chosen, address.page);
  const { act, isBusy } = useRequestAction(headingRef);
  return (
    <RequestList
      query={query}
      address={address}
      headingRef={headingRef}
      landedRef={landedRef}
      empty={
        <EmptyState
          icon={MapPin}
          title="Nenhum pedido enviado"
          description="Peça o endereço na página de um imóvel do catálogo."
          action={
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/imoveis/catalogo">Ver o catálogo</Link>
            </Button>
          }
        />
      }
    >
      {(request) => <SentCard key={request.id} request={request} act={act} isBusy={isBusy} />}
    </RequestList>
  );
}

type RequestPage<Row> = { data: Row[]; meta: components["schemas"]["PageMeta"]; situation: Situation };

function RequestList<Row>({
  query,
  address,
  headingRef,
  landedRef,
  empty,
  children,
}: SideProps & {
  query: UseQueryResult<RequestPage<Row>>;
  empty: React.ReactNode;
  children: (request: Row) => React.ReactNode;
}) {
  const { chosen, page, turnTo } = address;
  const shown = chosen ?? query.data?.situation ?? "open";
  const total = query.data?.meta.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / requestsPerPage));
  const isPastEnd = query.data?.data.length === 0 && total > 0 && page > pages;
  useEffect(() => {
    if (isPastEnd) turnTo(pages, "replace");
  });
  useLandingOnCard(query.data, landedRef);
  return (
    <>
      <FormField label="Situação">
        {(control) => (
          <NativeSelect
            {...control}
            value={slugs.find((slug) => situations[slug].situation === shown)}
            onChange={(event) => {
              const slug = slugs.find((one) => one === event.target.value);
              if (slug) address.choose(slug);
            }}
          >
            {slugs.map((slug) => (
              <NativeSelectOption key={slug} value={slug}>
                {situations[slug].label}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <p role="status" className="sr-only">
        {query.data && `${total} ${total === 1 ? "pedido" : "pedidos"} em ${slugs.map((slug) => situations[slug]).find(({ situation }) => situation === shown)?.label}.`}
      </p>
      <RecordBlock query={query} headingRef={headingRef} what="os pedidos">
        {({ data }) => {
          if (total === 0 && shown === "all") return empty;
          if (total === 0) {
            return (
              <EmptyState
                icon={MapPin}
                title="Nenhum pedido nesta situação"
                action={
                  <Button
                    variant="outline"
                    className="h-11 md:h-9"
                    onClick={() => {
                      headingRef.current?.focus();
                      address.choose("todos");
                    }}
                  >
                    Ver todos
                  </Button>
                }
              />
            );
          }
          return (
            <>
              <ul className="space-y-3">{data.map(children)}</ul>
              {pages > 1 && (
                <Pagination
                  page={page}
                  totalPages={pages}
                  total={total}
                  onPageChange={(next) => {
                    turnTo(next, "push");
                    headingRef.current?.focus();
                  }}
                />
              )}
            </>
          );
        }}
      </RecordBlock>
    </>
  );
}

// Who comes from a line of Início, whose address names the card, which is only drawn after the reading. Once for each
// address, and never from under somebody who is already in a field: only from the title, where the page starts, or from around.
function useLandingOnCard(data: unknown, landedRef: React.RefObject<string>) {
  useEffect(() => {
    const { hash } = window.location;
    if (!hash.startsWith(`#${cardId("")}`) || landedRef.current === hash) return;
    const card = shownElement(`[id=${JSON.stringify(hash.slice(1))}]`);
    if (!card || !(isFocusAround(card) || document.activeElement === shownTitle())) return;
    landedRef.current = hash;
    card.focus();
  }, [data, landedRef]);
}
