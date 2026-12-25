"use client";

import { useRef } from "react";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import { useFollowedDeals } from "../../shared/api/use-followed-deals";
import { FollowedDealText } from "../../shared/components/followed-deal";

export function FollowedDealsSection({ propertyId, ...section }: { id: string; title: string; propertyId: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useFollowedDeals(propertyId);
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <p className="text-sm text-muted-foreground">
        Você acompanha a etapa dos negócios que outras pessoas têm com este imóvel.
      </p>
      <RecordBlock query={query} headingRef={headingRef} what="os negócios de outras pessoas">
        {(deals) => (
          <>
            {deals.length === 0 && <p className="text-sm">Nenhum negócio de outra pessoa com este imóvel.</p>}
            {deals.length > 0 && (
              <ul ref={listRef} className="divide-y">
                {deals.map((deal, index) => (
                  <li key={index} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                    <FollowedDealText deal={deal} />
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
    </RecordSection>
  );
}
