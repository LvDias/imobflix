"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock, NoticeWait, withMore } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { useHeldListings, useMySite, useSiteAccess } from "../api/use-my-site";
import { reasonsOf } from "./words";

// Only with the site on and something out of it: loading and failing say nothing.
export function OffSiteBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const site = useMySite(useSiteAccess());
  const isOn = site.data?.state === "on" && site.data.listings.with_hold > 0;
  const query = useHeldListings(isOn);
  const total = query.data?.meta.total;
  if (!isOn) return <NoticeWait query={site} />;
  if (!query.data || !total) return <NoticeWait query={query} />;
  return (
    <HomeBlock
      title="Imóveis que saíram do site"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href="/meu-site#imoveis-no-site">{withMore("Ver em Meu site", total - query.data.data.length)}</Link>
        </Button>
      }
    >
      <ul className="divide-y">
        {query.data.data.map((listing) => (
          <li key={listing.property_id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <p className="font-semibold">{listing.title}</p>
            <p className="text-muted-foreground">{listing.code}</p>
            <p>{reasonsOf(listing)[0]?.text}</p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
