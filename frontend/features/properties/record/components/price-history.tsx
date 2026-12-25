"use client";

import { useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadMore } from "@/components/shared/load-more";
import { Money } from "@/components/shared/money-text";
import { RecordBlock } from "@/components/shared/record-block";
import { Button } from "@/components/ui/button";
import type { components } from "@/lib/api/schema";
import { priceKindLabels } from "../../shared/options";
import { usePriceChanges } from "../api/use-property-history";
import { Authorship } from "./authorship";

export function PriceChangeText({ price }: { price: components["schemas"]["PropertyPriceDto"] }) {
  const { from_cents: from, to_cents: to } = price;
  // Before it arrived, changed by somebody else.
  if (typeof to !== "number" && typeof from !== "number") return "Preço alterado";
  if (typeof to !== "number") return "Preço retirado";
  if (typeof from !== "number") {
    return (
      <>
        Preço informado: <Money cents={to} />
      </>
    );
  }
  return (
    <>
      <span className="sr-only">de </span>
      <Money cents={from} /> <span aria-hidden>→</span> <span className="sr-only">para </span>
      <Money cents={to} />
    </>
  );
}

export function PriceHistory({ propertyId }: { propertyId: string }) {
  const [open, setOpen] = useState(false);
  return (
    <FormSheet
      title="Histórico de preços"
      open={open}
      onOpenChange={setOpen}
      startsAtTitle
      readOnly
      trigger={
        <Button variant="outline" className="h-11 w-fit md:h-9">
          Ver histórico de preços
        </Button>
      }
    >
      <PriceChanges propertyId={propertyId} />
    </FormSheet>
  );
}

function PriceChanges({ propertyId }: { propertyId: string }) {
  const query = usePriceChanges(propertyId);
  const contentRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLOListElement>(null);
  return (
    <div ref={contentRef} tabIndex={-1} className="space-y-4">
      <RecordBlock query={query} headingRef={contentRef} what="o histórico de preços">
        {({ rows }) => (
          <>
            <ol ref={listRef} className="divide-y">
              {rows.map((change) => (
                <li key={change.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0">
                  <p className="font-semibold">
                    <PriceChangeText price={change} />
                  </p>
                  <p>{priceKindLabels[change.kind]}</p>
                  <Authorship {...change} />
                </li>
              ))}
            </ol>
            <LoadMore query={query} listRef={listRef}>
              Carregar mais
            </LoadMore>
          </>
        )}
      </RecordBlock>
    </div>
  );
}
