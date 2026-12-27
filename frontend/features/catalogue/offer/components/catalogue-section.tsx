"use client";

import Link from "next/link";
import { useRef } from "react";
import { audienceText, hasPage, statusOf, type DeskRow } from "@/components/shared/listing-copy/holds";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCatalogueAccess } from "../../shared/api/use-catalogue";
import { useOfferOf } from "../api/use-offers";

type Property = components["schemas"]["PropertyDto"];

const readersOf = (row: DeskRow) => audienceText(row).toLowerCase();

function summaryOf(row: DeskRow | null) {
  if (!row) return "Não está no catálogo";
  const { label } = statusOf(row);
  return row.is_shown ? `${label} · ${readersOf(row)}` : label;
}

// The row of the property that says whether other brokers see it.
export function CatalogueSection({ property, ...section }: { id: string; title: string; property: Property }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { canSee } = useCatalogueAccess();
  const isForSale = property.purpose !== "rent";
  const query = useOfferOf(property, canSee && isForSale);
  // 404: the account does not take part, and the page of the catalogue is what says why.
  if (!canSee || !isForSale || (query.error instanceof ApiError && query.error.status === 404)) return null;
  const { data } = query;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={data === undefined ? undefined : summaryOf(data)}>
      <RecordBlock query={query} headingRef={headingRef} what="o estado no catálogo">
        {(row) =>
          row ? (
            <div className="space-y-2 text-sm">
              <StatusBadge status={statusOf(row)} />
              <p>Quem vê: {readersOf(row)}.</p>
            </div>
          ) : (
            <p className="text-sm">Este imóvel não está no catálogo.</p>
          )
        }
      </RecordBlock>
      <div className="flex flex-wrap gap-2">
        {data && hasPage(data) && (
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={`/imoveis/catalogo/${data.offer_id}`}>Ver como os outros veem</Link>
          </Button>
        )}
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href="/imoveis/catalogo/meus">Abrir em Meus no catálogo</Link>
        </Button>
      </div>
    </RecordSection>
  );
}
