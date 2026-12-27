"use client";

import Link from "next/link";
import { useRef } from "react";
import { HomeBlock, NoticeWait, withMore } from "@/components/shared/home-block";
import { unitName } from "@/components/shared/property-text";
import { Button } from "@/components/ui/button";
import type { Unit } from "../../developments/api/use-units";
import { dayAndTime, dealEnded } from "../../developments/unit-texts";
import { useReservationNotices } from "../api/use-reservation-notices";

function noticeText({ reservation, situation }: Unit) {
  if (situation === "deal_ended" || !reservation) return dealEnded;
  return `${situation === "expired" ? "Venceu" : "Vence"} em ${dayAndTime(reservation.ends_at)}`;
}

// Only when there is something to say, as the price lists. Never who the customer is.
export function ReservationNoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useReservationNotices();
  const total = query.data?.meta.total;
  if (!query.data || !total) return <NoticeWait query={query} />;
  return (
    <HomeBlock
      title="Reservas para responder"
      count={total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Button asChild variant="outline" className="h-11 md:h-9">
          <Link href="/imoveis/empreendimentos">{withMore("Ver empreendimentos", total - query.data.data.length)}</Link>
        </Button>
      }
    >
      <ul className="divide-y">
        {query.data.data.map(({ development_name, unit }) => (
          <li key={unit.id} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={`/imoveis/empreendimentos/${unit.development_id}`}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {unitName(unit)}, {development_name}
            </Link>
            <p className="tabular-nums">{noticeText(unit)}</p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
