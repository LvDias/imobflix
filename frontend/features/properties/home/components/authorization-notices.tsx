"use client";

import { CircleAlert, Clock } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { formatDay } from "@/components/shared/dates";
import { HomeBlock, NoticeWait, withMore } from "@/components/shared/home-block";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { priceKindLabels } from "../../shared/options";
import { useAuthorizationNotices } from "../api/use-authorization-notices";

const purposeText = (purposes: (keyof typeof priceKindLabels)[]) =>
  purposes
    .map((purpose, index) => (index === 0 ? priceKindLabels[purpose] : priceKindLabels[purpose].toLowerCase()))
    .join(" e ");

// Only when there is something to say: loading or failing must not push the day's work around.
export function AuthorizationNoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useAuthorizationNotices();
  const total = query.data?.meta.total;
  if (!query.data || !total) return <NoticeWait query={query} />;
  return (
    <HomeBlock
      title="Autorizações vencendo ou vencidas"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href="/imoveis?autorizacao=vencendo-ou-vencida">
            {withMore("Ver imóveis", total - query.data.data.length)}
          </Link>
        </Button>
      }
    >
      <ul className="divide-y">
        {query.data.data.map(({ code, ends_on, has_ended, is_urgent, property_id, purposes, title }) => (
          <li key={`${property_id} ${purposes.join()} ${ends_on}`} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/imoveis/${property_id}`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {title}
            </Link>
            <p className="text-muted-foreground">
              {code} · {purposeText(purposes)}
            </p>
            <p className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <span>
                {has_ended ? "Venceu" : "Vence"} em <time dateTime={ends_on}>{formatDay(ends_on)}</time>
              </span>
              {has_ended ? (
                <StatusBadge status={{ label: "Vencida", icon: CircleAlert, tone: "destructive" }} />
              ) : (
                is_urgent && <StatusBadge status={{ label: "Últimos dias", icon: Clock, tone: "warning" }} />
              )}
            </p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
