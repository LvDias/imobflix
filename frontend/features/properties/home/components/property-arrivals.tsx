"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock } from "@/components/shared/home-block";
import { Button } from "@/components/ui/button";
import { useCurrentUser } from "@/lib/session";
import { useInAgency, useProperties } from "../../shared/api/use-properties";

// Only when there is one: loading or failing must not push the day's work around. None arrives in an agency.
export function PropertyArrivalsBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: user } = useCurrentUser();
  const inAgency = useInAgency();
  const canRead = user?.properties_enabled && user.workspace?.permissions.includes("property:read");
  const query = useProperties({ filters: { arrival: "pending" }, page: 1, perPage: 1, enabled: Boolean(canRead) && !inAgency });
  const total = query.data?.meta.total;
  if (!total) return null;
  return (
    <HomeBlock
      title="Imóveis que chegaram"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href="/imoveis?chegada=pendentes">Ver imóveis</Link>
        </Button>
      }
    >
      <p className="text-sm">Confira cada um.</p>
    </HomeBlock>
  );
}
