"use client";

import Link from "next/link";
import { useLayoutEffect, useRef, useState } from "react";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { propertyPrices, propertyStatuses } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import type { ContactProperty, useContactProperties } from "../api/use-record";

const shownAtFirst = 5;

export function PropertiesBlock({
  query,
  hadFocusRef,
  ...section
}: {
  id: string;
  title: string;
  query: ReturnType<typeof useContactProperties>;
  hadFocusRef: React.RefObject<boolean>;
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
    <RecordSection {...section} headingRef={headingRef}>
      {seesOnlySome && (
        <p className="text-sm text-muted-foreground">Aqui aparecem só os imóveis cujo proprietário você pode ver.</p>
      )}
      <RecordBlock query={query} headingRef={headingRef} what="os imóveis deste cliente">
        {({ rows, total }) => (
          <>
            {rows.length === 0 && <p className="text-sm text-muted-foreground">Nenhum imóvel para mostrar.</p>}
            {rows.length > 0 && (
              <ul ref={listRef} className="divide-y">
                {(all ? rows : rows.slice(0, shownAtFirst)).map((property) => (
                  <PropertyRow key={property.id} property={property} />
                ))}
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
