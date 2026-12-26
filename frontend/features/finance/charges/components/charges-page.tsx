"use client";

import Link from "next/link";
import { useRef } from "react";
import { BellRing } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { entryGroups } from "../../shared/amounts";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { currentPeriod, monthName } from "../../shared/periods";
import { useCharges, type ChargeList } from "../api/charges";
import { ChargeLists } from "./charge-lists";
import { ChargeSheet, useChargeSheet, type ChargeSheetState } from "./charge-sheet";

export const chargesError = "Não foi possível carregar as cobranças.";

export function ChargesPage() {
  const sheet = useChargeSheet();
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <FinancePage
      title="Cobranças"
      description="Cobranças que se repetem e quando pagar cada uma."
      actions={<NewChargeButton showFrom={sheet.showFrom} />}
      skeleton={<ChargesSkeleton />}
    >
      {({ book }) => (
        <>
          <Charges bookId={book.id} showFrom={sheet.showFrom} headingRef={headingRef} />
          <ChargeSheet
            key={book.id}
            sheet={sheet}
            book={{ id: book.id, label: bookLabel(book) }}
            headingRef={headingRef}
          />
        </>
      )}
    </FinancePage>
  );
}

type ShowFrom = ChargeSheetState["showFrom"];

function NewChargeButton({ showFrom }: { showFrom: ShowFrom }) {
  return (
    <Button className="h-11 max-md:w-full md:h-9" onClick={(event) => showFrom(event.currentTarget, { mode: "new" })}>
      Nova cobrança
    </Button>
  );
}

function Charges({
  bookId,
  showFrom,
  headingRef,
}: {
  bookId: string;
  showFrom: ShowFrom;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  return (
    <FinanceBlock query={useCharges(bookId)} errorText={chargesError} skeleton={<ChargesSkeleton />}>
      {({ data, totals }) =>
        data.length === 0 ? (
          <>
            <EmptyState
              icon={BellRing}
              title="Nenhuma cobrança cadastrada"
              description="Cadastre as contas que se repetem e receba um aviso antes do vencimento."
              action={<NewChargeButton showFrom={showFrom} />}
            />
            <WaitingExpenses />
          </>
        ) : (
          <div className="space-y-6">
            <section aria-labelledby="resumo-das-cobrancas" className="space-y-2">
              <h2 id="resumo-das-cobrancas" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
                Resumo
              </h2>
              <Totals totals={totals} />
              <WaitingExpenses />
            </section>
            <ChargeLists charges={data} show={showFrom} />
          </div>
        )
      }
    </FinanceBlock>
  );
}

// A bill registered as an entry has no due date here: only its day, in the list of the month.
function WaitingExpenses() {
  const { href } = useFinanceAddress();
  const { year, month } = currentPeriod("month");
  return (
    <p className="text-sm">
      O que você lançou como Aguardando não aparece aqui.{" "}
      <Link
        href={href("/financeiro/lancamentos", {
          ano: String(year),
          mes: String(month),
          grupo: entryGroups.expense.slug,
          situacao: "aguardando",
        })}
        className="inline-flex min-h-11 items-center text-primary underline underline-offset-4 md:min-h-6"
      >
        Ver gastos aguardando de {monthName(month)}
      </Link>
    </p>
  );
}

const countOf = (charges: number) => `${charges} ${charges === 1 ? "cobrança" : "cobranças"}`;

function Totals({ totals: { late, late_deactivated } }: { totals: ChargeList["totals"] }) {
  if (late.charges === 0 && late_deactivated.charges === 0) return <p className="text-sm">Nada em atraso.</p>;
  return (
    <>
      <dl className="grid gap-4 rounded-xl border bg-card p-4 text-sm md:grid-cols-2">
        <div>
          <dt className="text-muted-foreground">Em atraso</dt>
          <dd className="text-lg font-semibold">
            <Money cents={late.amount} />
          </dd>
          <dd className="text-muted-foreground">{late.charges > 0 ? countOf(late.charges) : "Nada em atraso."}</dd>
        </div>
        {late_deactivated.charges > 0 && (
          <div>
            <dt className="text-muted-foreground">Em atraso em cobranças desativadas</dt>
            <dd className="text-lg font-semibold">
              <Money cents={late_deactivated.amount} />
            </dd>
            <dd className="text-muted-foreground">{countOf(late_deactivated.charges)}. Fora do total acima.</dd>
          </div>
        )}
      </dl>
      <p className="text-sm text-muted-foreground">Calculado pelo valor de referência.</p>
    </>
  );
}

function ChargesSkeleton() {
  return (
    <div className="space-y-6">
      <Skeleton className="h-24 w-full" />
      <div className="space-y-2">
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-14 w-full" />
        ))}
      </div>
    </div>
  );
}
