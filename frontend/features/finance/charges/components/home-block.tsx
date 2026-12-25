"use client";

import { useRef } from "react";
import Link from "next/link";
import { hasFailed, HomeBlock, NoticeWait } from "@/components/shared/home-block";
import { Money } from "@/components/shared/money-text";
import { shownTitle } from "@/components/shared/shown-element";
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
  const total = meta?.total ?? 0;
  // Each link opens one book, so with several each one tells its own number.
  const links = books
    .filter(({ count }) => count > 0)
    .map(({ book, count }) => ({
      id: book.id,
      text: books.length > 1 ? `${book.name} (${count})` : total > notices.length ? `Ver todas (${total})` : "Ver todas",
    }));

  // With the last charge paid the block leaves, and the sheet that paid it has no heading to give the focus to.
  const landingRef = {
    get current() {
      return headingRef.current ?? (shownTitle() as HTMLHeadingElement | null);
    },
  };
  return (
    <>
      {!total && !hasFailed(query) ? (
        <NoticeWait query={query} />
      ) : (
        <HomeBlock
          title="Cobranças a vencer"
          count={meta?.total}
          empty=""
          query={query}
          headingRef={headingRef}
          action={
            links.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {links.map(({ id, text }) => (
                  <Button key={id} asChild variant="outline" className="h-auto min-h-11 whitespace-normal md:min-h-9">
                    <Link href={href("/financeiro/avisos", { livro: id })} className="wrap-anywhere">
                      {books.length > 1 && <><span className="sr-only">Ver cobranças:</span>{" "}</>}
                      {text}
                    </Link>
                  </Button>
                ))}
              </div>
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
      )}
      <ChargeSheet
        sheet={sheet}
        book={{ id: paying?.id ?? "", label: paying?.name ?? "" }}
        headingRef={landingRef}
      />
    </>
  );
}
