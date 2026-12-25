"use client";

import Link from "next/link";
import { useRef } from "react";
import { businessDate } from "@/components/shared/business-date";
import { HomeBlock, NoticeWait, withMore } from "@/components/shared/home-block";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useMonthNotices } from "../api/use-due-rentals";
import type { MonthRental } from "../schemas/month";
import { lateText, monthPath, monthTitle } from "./month-texts";

const notices = {
  late: { title: "Aluguéis em atraso", more: "Ver aluguéis em atraso", href: "/imoveis/alugueis?mostrar=atraso" },
  transfer: { title: "Repasses para fazer", more: "Ver repasses", href: "/imoveis/alugueis?mostrar=repassar" },
};

function noticeText(kind: keyof typeof notices, { daysLate, dueOn, month, transferOn }: MonthRental["month"]) {
  if (kind === "late") return `${monthTitle(month)} · venceu em ${formatDay(dueOn)}, ${lateText(daysLate)}`;
  if (transferOn === businessDate()) return `${monthTitle(month)} · para hoje`;
  return `${monthTitle(month)}${transferOn ? ` · desde ${formatDay(transferOn)}` : ""}`;
}

// Only when there is something to say, as the other notices of Início. No amount and no name.
export function MonthNoticesBlock({ kind }: { kind: keyof typeof notices }) {
  const query = useMonthNotices(kind);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { href, more, title } = notices[kind];
  if (!query.data?.total) return <NoticeWait query={query} />;
  return (
    <HomeBlock
      title={title}
      count={query.data.total}
      empty=""
      query={query}
      headingRef={headingRef}
      action={
        <Link href={href} className="inline-flex min-h-11 items-center text-sm text-primary underline md:min-h-0">
          {withMore(more, query.data.total - query.data.rows.length)}
        </Link>
      }
    >
      <ul className="divide-y">
        {query.data.rows.map((rental) => (
          <li key={`${rental.month.rentalId} ${rental.month.month}`} className="space-y-1 py-3 text-sm wrap-anywhere">
            <Link
              href={monthPath(rental)}
              className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
            >
              {rental.title}
            </Link>
            <p className="tabular-nums">
              <span className="text-muted-foreground">{rental.code}</span> · {noticeText(kind, rental.month)}
            </p>
          </li>
        ))}
      </ul>
    </HomeBlock>
  );
}
