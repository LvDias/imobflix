"use client";

import Link from "next/link";
import { useRef } from "react";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import type { components } from "@/lib/api/schema";
import { useListingOf, useSiteAccess } from "../api/use-my-site";
import { reasonsOf, statusOf } from "./words";

type Property = components["schemas"]["PropertyDto"];

// The row of the property that says whether it is on the site.
export function SiteSection({ property, ...section }: { id: string; title: string; property: Property }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const hasAccess = useSiteAccess();
  const query = useListingOf(property, hasAccess);
  if (!hasAccess) return null;
  const { data } = query;
  return (
    <RecordSection {...section} headingRef={headingRef} summary={data ? statusOf(data).label : data === null ? "Fora do site" : undefined}>
      <RecordBlock query={query} headingRef={headingRef} what="o estado no site">
        {(listing) =>
          listing ? (
            <div className="space-y-2 text-sm">
              <StatusBadge status={statusOf(listing)} />
              {reasonsOf(listing).map(({ text }) => (
                <p key={text}>{text}</p>
              ))}
            </div>
          ) : (
            <p className="text-sm">Este imóvel não foi escolhido para o seu site.</p>
          )
        }
      </RecordBlock>
      <Button asChild variant="outline" className="h-11 md:h-9">
        <Link href="/meu-site#imoveis-no-site">Abrir em Meu site</Link>
      </Button>
    </RecordSection>
  );
}
