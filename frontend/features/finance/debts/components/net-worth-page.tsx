"use client";

import { useState } from "react";
import Link from "next/link";
import { Fold } from "@/components/shared/fold";
import { Money, type MoneySign } from "@/components/shared/money-text";
import { Skeleton } from "@/components/ui/skeleton";
import { entryGroups } from "../../shared/amounts";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { currentPeriod, wholeYear } from "../../shared/periods";
import { useNetWorth, type NetWorth } from "../api/net-worth";
import { Assets } from "./assets";
import { DebtRowsSkeleton } from "./card-debts";

const columns = "grid gap-8 xl:grid-cols-[24rem_minmax(0,1fr)] xl:items-start";

export function NetWorthPage() {
  return (
    <FinancePage
      title="Patrimônio"
      description="Situação de hoje."
      skeleton={
        <div className={columns}>
          <StatementSkeleton />
          <DebtRowsSkeleton />
        </div>
      }
    >
      {({ book }) => (
        <div key={book.id} className={columns}>
          <Statement bookId={book.id} />
          <Assets book={book} />
        </div>
      )}
    </FinancePage>
  );
}

function Statement({ bookId }: { bookId: string }) {
  const { href } = useFinanceAddress();
  const [isExplained, setExplained] = useState(false);
  const today = currentPeriod("month");
  // The number adds up every year and the list shows one: the link says which. In January the new one is still empty.
  const year = today.month === 1 ? today.year - 1 : today.year;
  const investments = href("/financeiro/lancamentos", {
    ano: String(year),
    mes: wholeYear,
    grupo: `${entryGroups.investment.slug},${entryGroups.redemption.slug}`,
    situacao: "efetivado",
  });
  const debts = href("/financeiro/dividas");
  const lines: { label: string; part: keyof NetWorth; sign: MoneySign; href: string; link?: string }[] = [
    { label: "Bens", part: "assets", sign: "+", href: "#bens" },
    { label: "Investimentos acumulados", part: "investments", sign: "+", href: investments, link: `Ver os de ${year}` },
    { label: "Dívidas de cartão", part: "card_debts", sign: "−", href: debts },
    { label: "Empréstimos", part: "loans", sign: "−", href: debts },
  ];
  return (
    <section aria-labelledby="composicao" className="max-w-md min-w-0 space-y-2">
      <h2 id="composicao" className="text-base font-semibold">
        Composição
      </h2>
      <FinanceBlock
        query={useNetWorth(bookId)}
        errorText="Não foi possível carregar o patrimônio."
        skeleton={<StatementSkeleton />}
      >
        {(parts) => (
          <div className="space-y-2 text-sm">
            <dl>
              {lines.map(({ label, part, sign, href: path, link }) => (
                <div key={label} className="flex items-center justify-between gap-4 large-text:flex-wrap">
                  <dt className="flex min-w-0 flex-wrap items-center gap-x-2">
                    {link && label}
                    <Link
                      href={path}
                      className="inline-flex min-h-11 items-center text-primary underline underline-offset-4"
                    >
                      {link ?? label}
                      {link && <span className="sr-only">, {label}</span>}
                    </Link>
                  </dt>
                  <dd className="shrink-0 large-text:shrink">
                    <Money cents={parts[part]} sign={sign} />
                  </dd>
                </div>
              ))}
              <div className="flex flex-wrap items-center justify-between gap-x-4 border-t py-3 text-base font-semibold">
                <dt>Patrimônio líquido</dt>
                <dd className="ml-auto">
                  <Money cents={parts.net_worth} />
                </dd>
              </div>
            </dl>
            {parts.net_worth < 0 && <p>Suas dívidas são maiores que seus bens e investimentos.</p>}
            <p className="text-muted-foreground">
              Não entram o saldo das contas bancárias nem as faturas de cartão em aberto.
            </p>
            <Fold
              title="Como os investimentos são contados"
              summary="O investido menos o resgatado."
              isOpen={isExplained}
              onToggle={() => setExplained(!isExplained)}
            >
              <p>
                Os investimentos são o que você investiu menos o que resgatou, efetivado até hoje neste livro. Rendimentos
                não entram.
              </p>
            </Fold>
          </div>
        )}
      </FinanceBlock>
    </section>
  );
}

function StatementSkeleton() {
  return (
    <div className="max-w-md space-y-3">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="h-8 w-full" />
      ))}
    </div>
  );
}
