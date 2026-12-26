"use client";

import Link from "next/link";
import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { focusNext, useAfterRedraw } from "@/components/shared/focus-next";
import { propertyPrices, propertyStatuses } from "@/components/shared/property-text";
import { nothingYet } from "@/components/shared/record-rows";
import { shownTitle } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { useRefusal } from "@/components/shared/use-refused-record";
import { Button } from "@/components/ui/button";
import { states } from "@/features/customers/properties/components/rental-texts";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import type { ContactProperty, ContactRental, useContactProperties, useContactRentals } from "../api/use-record";

const shownAtFirst = 5;

type Rows<Row> = Pick<ReturnType<typeof useContactProperties>, "error" | "errorUpdateCount" | "isLoadingError" | "isPending"> & {
  data?: { rows: Row[]; total: number };
};
type Section = { id: string; title: string; hadFocusRef: React.RefObject<boolean> };

// Whether the record has the block: most customers have nothing to show in it. When it leaves with the focus, the title of
// the page takes it.
export function useOwnBlock(contactId: string, query: Rows<unknown>, isAllowed: boolean) {
  const { seesOnlySome } = usePropertyAccess();
  const isRetrying = query.isPending && query.errorUpdateCount > 0;
  // "Not found" is also the answer of an account without properties: asking again brings the same.
  const hasNone = useRefusal(contactId, query) === "gone";
  const isShown =
    isAllowed && !hasNone && (seesOnlySome || query.isLoadingError || isRetrying || Boolean(query.data?.total));
  const hadFocusRef = useRef(false);
  useEffect(() => {
    if (isShown || !hadFocusRef.current) return;
    hadFocusRef.current = false;
    focusNext(null, shownTitle());
  }, [isShown]);
  return { isShown, hadFocusRef };
}

export function PropertiesBlock(props: Section & { query: ReturnType<typeof useContactProperties> }) {
  return (
    <OwnBlock
      {...props}
      what="os imóveis deste cliente"
      onlySome="Aqui aparecem só os imóveis cujo proprietário você pode ver."
      none="Nenhum imóvel para mostrar."
      draw={(property) => <PropertyRow key={property.id} property={property} />}
    />
  );
}

export function RentalsBlock(props: Section & { query: ReturnType<typeof useContactRentals> }) {
  const { data } = props.query;
  const inForce = data?.rows.filter(({ state }) => state === "in_force").length;
  return (
    <OwnBlock
      {...props}
      // Said only with every rental read.
      summary={inForce && data?.rows.length === data?.total ? `${inForce} em vigor` : undefined}
      what="as locações deste cliente"
      onlySome="Aqui aparecem só as locações dos imóveis que você pode ver."
      none="Nenhuma locação para mostrar."
      draw={(rental) => <RentalRow key={rental.id} rental={rental} />}
    />
  );
}

function OwnBlock<Row extends { id: string }>({
  query,
  hadFocusRef,
  what,
  onlySome,
  none,
  draw,
  summary,
  ...section
}: Section & {
  summary?: string;
  query: UseInfiniteQueryResult<{ rows: Row[]; total: number }>;
  what: string;
  onlySome: string;
  none: string;
  draw: (row: Row) => React.ReactNode;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const afterRedraw = useAfterRedraw();
  const [all, setAll] = useState(false);
  const { seesOnlySome } = usePropertyAccess();
  // Runs with the block still on the page, so it knows whether the focus leaves with it.
  useLayoutEffect(() => {
    const block = headingRef.current?.closest("section");
    hadFocusRef.current = false;
    return () => {
      hadFocusRef.current = block?.contains(document.activeElement) ?? false;
    };
  }, [hadFocusRef]);
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      summary={summary ?? (query.data && (query.data.total === 0 ? nothingYet : String(query.data.total)))}
    >
      {seesOnlySome && <p className="text-sm text-muted-foreground">{onlySome}</p>}
      <RecordBlock query={query} headingRef={headingRef} what={what}>
        {({ rows, total }) => (
          <>
            {rows.length === 0 && <p className="text-sm text-muted-foreground">{none}</p>}
            {rows.length > 0 && (
              <ul ref={listRef} className="divide-y">
                {(all ? rows : rows.slice(0, shownAtFirst)).map(draw)}
              </ul>
            )}
            {!all && total > shownAtFirst && (
              <Button
                variant="outline"
                className="h-11 w-full md:h-9 md:w-fit"
                onClick={() => {
                  setAll(true);
                  afterRedraw(() => {
                    const next = listRef.current?.children[shownAtFirst];
                    if (next instanceof HTMLElement) next.focus();
                  });
                }}
              >
                Ver todos ({total})
              </Button>
            )}
            {all && (
              <LoadMore query={query} listRef={listRef}>
                Carregar mais
              </LoadMore>
            )}
          </>
        )}
      </RecordBlock>
    </RecordSection>
  );
}

function PropertyRow({ property }: { property: ContactProperty }) {
  const prices = propertyPrices(property);
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p>
        <Link href={`/imoveis/${property.id}`} className="text-primary underline wrap-anywhere">
          {property.title}
        </Link>
      </p>
      <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="tabular-nums">{property.code}</span>
        <StatusBadge status={propertyStatuses[property.status]} />
      </p>
      {prices.map((price) => (
        <p key={price} className="tabular-nums">
          {price}
        </p>
      ))}
      {prices.length === 0 && <p className="text-muted-foreground">Preço não informado</p>}
    </li>
  );
}

const roles: Record<ContactRental["roles"][number], string> = {
  landlord: "Locador",
  tenant: "Inquilino",
  guarantor: "Fiador",
};

function RentalRow({ rental }: { rental: ContactRental }) {
  const { code, ended_on, ends_on, is_property_removed, property_id, rental_id, starts_on, state, title } = rental;
  const end = ended_on ? `encerrada em ${formatDay(ended_on)}` : ends_on ? `até ${formatDay(ends_on)}` : "sem prazo";
  return (
    <li tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
      <p className="wrap-anywhere">
        {is_property_removed ? (
          `${title} (imóvel removido)`
        ) : (
          <Link href={`/imoveis/${property_id}?locacao=${rental_id}`} className="text-primary underline">
            {title}
          </Link>
        )}
      </p>
      <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span className="tabular-nums">{code}</span>
        <StatusBadge status={states[state]} />
      </p>
      <p>{rental.roles.map((role) => roles[role]).join(" e ")}</p>
      <p className="tabular-nums">
        De {formatDay(starts_on)}, {end}
      </p>
    </li>
  );
}
