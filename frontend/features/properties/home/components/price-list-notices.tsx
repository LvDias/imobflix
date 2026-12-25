"use client";

import Link from "next/link";
import { useRef } from "react";
import { formatDay } from "@/components/shared/dates";
import { HomeBlock } from "@/components/shared/home-block";
import { StatusBadge } from "@/components/shared/status-badge";
import { expiredList } from "../../developments/components/development-cards";
import { usePriceListNotices } from "../api/use-price-list-notices";

// Only when there is something to say: loading or failing must not push the day's work around.
export function PriceListNoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = usePriceListNotices();
  const total = query.data?.meta.total;
  if (!query.data || !total) return null;
  return (
    <HomeBlock
      title="Tabelas de preços vencendo ou vencidas"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
    >
      <ul className="divide-y">
        {query.data.data.map(({ development_id, development_name, ends_on, state }) => (
          <li key={development_id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/imoveis/empreendimentos/${development_id}`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {development_name}
            </Link>
            <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <span>
                {state === "expired" ? "Venceu" : "Vence"} em <time dateTime={ends_on}>{formatDay(ends_on)}</time>
              </span>
              {state === "expired" && <StatusBadge status={{ ...expiredList, label: "Vencida" }} />}
            </p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
