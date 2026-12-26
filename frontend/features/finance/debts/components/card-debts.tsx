"use client";

import { useRef } from "react";
import { CircleAlert } from "lucide-react";
import { Money } from "@/components/shared/money-text";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { NewButton, RowButton } from "../../shared/components/rows";
import { useCardDebts, type CardDebt, type CardDebtList, type Payoff } from "../api/debts";
import { endText, monthsText, neverPaidOff, shownRate } from "../texts";
import { CardDebtForm } from "./card-debt-form";
import { PayoffSimulator } from "./payoff-simulator";
import { SectionHeader } from "./section-header";

type RowsProps = { book: Book; list: CardDebtList; headingRef: HeadingRef };
type RowProps = { debt: CardDebt; payoff?: Payoff | null; index: number; name: React.ReactNode };

export function CardDebts({ book }: { book: Book }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const wide = useMediaQuery("(min-width: 1280px)");
  return (
    <section aria-labelledby="dividas-de-cartao" className="space-y-4">
      <SectionHeader
        id="dividas-de-cartao"
        title="Dívidas de cartão"
        headingRef={headingRef}
        action={
          <RecordSheet
            trigger={<NewButton>Nova dívida</NewButton>}
            title="Nova dívida"
            description={`Livro: ${bookLabel(book)}`}
            headingRef={headingRef}
          >
            {(close) => <CardDebtForm bookId={book.id} headingRef={headingRef} onClose={close} />}
          </RecordSheet>
        }
      >
        <p>Saldos de cartão que ficaram para trás e geram juros. As faturas em dia ficam em Cartões.</p>
        <p>
          Ao pagar, lance como gasto só os juros e atualize o saldo aqui. As compras já foram contadas quando você as
          lançou.
        </p>
      </SectionHeader>
      <FinanceBlock
        query={useCardDebts(book.id)}
        errorText="Não foi possível carregar as dívidas."
        skeleton={<DebtRowsSkeleton />}
      >
        {(list) => {
          if (list.data.length === 0) return <p className="text-sm">Nenhuma dívida de cartão.</p>;
          const rows = { book, list, headingRef };
          return (
            <div className="space-y-4">
              {wide ? <DebtTable {...rows} /> : <DebtRows {...rows} />}
              <PayoffSimulator bookId={book.id} plan={list.plan} />
            </div>
          );
        }}
      </FinanceBlock>
    </section>
  );
}

function rowsOf({ book, list, headingRef }: RowsProps): RowProps[] {
  const payoffs = new Map(list.plan.debts.map(({ id, payoff }) => [id, payoff]));
  return list.data.map((debt, index) => ({
    debt,
    payoff: payoffs.get(debt.id),
    index,
    name: (
      <RecordSheet
        trigger={<RowButton>{debt.name}</RowButton>}
        title={debt.name}
        noticeName="Dívida de cartão"
        description={`Livro: ${bookLabel(book)}`}
        headingRef={headingRef}
      >
        {(close) => <CardDebtForm bookId={book.id} debt={debt} headingRef={headingRef} onClose={close} />}
      </RecordSheet>
    ),
  }));
}

const PayFirst = () => <Badge variant="outline">Pague esta primeiro</Badge>;

const NeverPaidOff = () => (
  <span className="flex items-start gap-1.5">
    <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
    {neverPaidOff}
  </span>
);

function DebtRows(props: RowsProps) {
  return (
    <ol className="divide-y rounded-xl border bg-card">
      {rowsOf(props).map(({ debt, payoff, index, name }) => (
        <li key={debt.id} className="space-y-1 px-4 py-3 text-sm tabular-nums">
          <div className="flex items-baseline gap-2">
            <span className="text-base font-semibold md:text-sm">{index + 1}.</span>
            {name}
          </div>
          {index === 0 && (
            <div className="pb-1">
              <PayFirst />
            </div>
          )}
          <div className="grid gap-x-6 gap-y-1 md:grid-cols-2">
            <p>
              Saldo <Money cents={debt.balance} className="font-semibold" />
            </p>
            <p>Taxa {shownRate(debt.monthly_rate)} ao mês</p>
            <p>
              Pagamento <Money cents={debt.monthly_payment} /> por mês
            </p>
            {payoff ? (
              <>
                <p>
                  Quita em {monthsText(payoff.months)} ({endText(payoff)})
                </p>
                <p>
                  Juros até o fim: <Money cents={payoff.interest} />
                </p>
              </>
            ) : (
              <NeverPaidOff />
            )}
          </div>
        </li>
      ))}
    </ol>
  );
}

function DebtTable(props: RowsProps) {
  return (
    <div className="rounded-xl border bg-card">
      <Table className="table-fixed">
        <TableCaption className="sr-only">Dívidas de cartão, na ordem de pagamento</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="w-[4.25rem] pl-4">Ordem</TableHead>
            <TableHead>Dívida</TableHead>
            <TableHead className="w-[9.75rem] text-right">Saldo</TableHead>
            <TableHead className="w-[5.5rem] py-2 text-right whitespace-normal">Taxa ao mês</TableHead>
            <TableHead className="w-[9.75rem] text-right">Pagamento</TableHead>
            <TableHead className="w-[8.75rem]">Quita em</TableHead>
            <TableHead className="w-[11.75rem] pr-4 text-right">Juros</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rowsOf(props).map(({ debt, payoff, index, name }) => (
            <TableRow key={debt.id} className="tabular-nums">
              <TableCell className="pl-4 font-semibold">{index + 1}</TableCell>
              <TableCell className="whitespace-normal">
                {name}
                {index === 0 && <PayFirst />}
              </TableCell>
              <TableCell className="text-right">
                <Money cents={debt.balance} />
              </TableCell>
              <TableCell className="text-right">{shownRate(debt.monthly_rate)}</TableCell>
              <TableCell className="text-right">
                <Money cents={debt.monthly_payment} />
              </TableCell>
              {payoff ? (
                <>
                  <TableCell className="whitespace-normal">
                    {monthsText(payoff.months)}
                    <span className="block text-muted-foreground">{endText(payoff)}</span>
                  </TableCell>
                  <TableCell className="pr-4 text-right">
                    <Money cents={payoff.interest} />
                  </TableCell>
                </>
              ) : (
                <TableCell colSpan={2} className="pr-4 whitespace-normal">
                  <NeverPaidOff />
                </TableCell>
              )}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

export function DebtRowsSkeleton() {
  return (
    <div className="space-y-2">
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-14 w-full" />
      ))}
    </div>
  );
}
