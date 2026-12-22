"use client";

import { useRef } from "react";
import Link from "next/link";
import { HomeBlock } from "@/components/shared/home-block";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { useChargeNotices } from "../../shared/api/use-counts";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { ChargeBadges, dueText } from "./charge-facts";
import { PayButton } from "./charge-lists";
import { ChargeSheet, useChargeSheet } from "./charge-sheet";

export function ChargesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const sheet = useChargeSheet();
  const query = useChargeNotices();
  const { href } = useFinanceAddress();
  const { data: notices = [], meta, books = [] } = query.data ?? {};
  const paying = books.find(({ book }) => book.id === sheet.shown?.charge?.book_id)?.book;
  const [first] = notices;

  if (query.data && books.length === 0) return null;
  return (
    <>
      <HomeBlock
        title="Cobranças a vencer"
        count={meta?.total}
        empty="Nenhuma cobrança para ver agora."
        query={query}
        headingRef={headingRef}
        action={
          first && (
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href={href("/financeiro/avisos", { livro: first.book.id })}>
                {meta && meta.total > notices.length ? `Ver todos (${meta.total})` : "Ver todos os avisos"}
              </Link>
            </Button>
          )
        }
      >
        <ul className="divide-y">
          {notices.map(({ book, charge }) => (
            <li
              key={charge.id}
              className="flex flex-col gap-2 py-3 text-sm md:flex-row md:items-center md:justify-between md:gap-4"
            >
              <div className="min-w-0 space-y-1">
                <p className="text-base font-semibold wrap-anywhere md:text-sm">{charge.name}</p>
                <ChargeBadges charge={charge} />
                <p className="text-muted-foreground">
                  <Money cents={charge.amount} /> · {dueText(charge)}
                </p>
                {books.length > 1 && <p className="wrap-anywhere text-muted-foreground">{book.name}</p>}
              </div>
              <PayButton charge={charge} show={sheet.showFrom} />
            </li>
          ))}
        </ul>
      </HomeBlock>
      <ChargeSheet
        sheet={sheet}
        book={{ id: paying?.id ?? "", label: paying?.name ?? "" }}
        headingRef={headingRef}
      />
    </>
  );
}
