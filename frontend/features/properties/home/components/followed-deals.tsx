"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock } from "@/components/shared/home-block";
import { useMyFollowedDeals } from "../../shared/api/use-followed-deals";
import { FollowedDealText } from "../../shared/components/followed-deal";

// Only when there is something to say, as the notices. The API gives the last ones, and not how many there are.
export function FollowedDealsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useMyFollowedDeals();
  if (!query.data?.length) return null;
  return (
    <HomeBlock
      title="Seus imóveis em negociação"
      count={query.data.length}
      showsCount={false}
      empty=""
      query={query}
      headingRef={headingRef}
    >
      <ul className="divide-y">
        {query.data.map((deal, index) => (
          <li key={index} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/imoveis/${deal.property_id}`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {deal.title}
            </Link>
            <p className="text-muted-foreground">{deal.code}</p>
            <FollowedDealText deal={deal} />
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
