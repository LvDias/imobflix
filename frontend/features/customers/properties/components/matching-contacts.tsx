"use client";

import Link from "next/link";
import { useRef } from "react";
import { nothingYet } from "@/components/shared/record-rows";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { MatchReasons } from "@/features/customers/shared/components/match-reasons";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { reasonsOfContact } from "@/features/customers/shared/components/search-text";
import type { components } from "@/lib/api/schema";
import { useMatchingContacts } from "../api/use-matching-contacts";

type Section = {
  id: string;
  title: string;
  // The overview has no version.
  property: Pick<components["schemas"]["PropertyDto"], "id" | "category" | "city" | "district"> & { version?: number };
};

export function MatchingContacts({ id, title, property }: Section) {
  return usePropertyAccess().matchesCustomers ? <Matching id={id} title={title} property={property} /> : null;
}

function Matching({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useMatchingContacts(property);
  const total = query.data?.total;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={total === undefined ? undefined : total ? String(total) : nothingYet}>
      <RecordBlock query={query} headingRef={headingRef} what="quem procura um imóvel como este">
        {({ isAvailable, rows, total }) => (
          <>
            {!isAvailable && (
              <p className="text-sm">
                Este imóvel não está disponível. Quando estiver, aqui aparece quem procura um como ele.
              </p>
            )}
            {isAvailable && total === 0 && <p className="text-sm">Nenhum cliente seu procura um imóvel como este.</p>}
            {total > 0 && (
              <ul ref={listRef} className="divide-y">
                {rows.map(({ id, name, search }) => (
                  <li key={id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
                    <p>
                      <Link href={`/clientes/${id}`} className="text-primary underline wrap-anywhere">
                        {name}
                      </Link>
                    </p>
                    <MatchReasons reasons={reasonsOfContact(search, property)} />
                  </li>
                ))}
              </ul>
            )}
            <LoadMore query={query} listRef={listRef}>
              Carregar mais
            </LoadMore>
          </>
        )}
      </RecordBlock>
      <p className="text-sm text-muted-foreground">
        Preencha O que procura no cadastro do cliente para ele aparecer aqui. O Imobflix não avisa o cliente.
      </p>
    </RecordSection>
  );
}
