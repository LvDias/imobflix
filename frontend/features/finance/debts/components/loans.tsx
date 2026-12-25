"use client";

import { useRef } from "react";
import { ChevronDown } from "lucide-react";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { NewButton, RowButton } from "../../shared/components/rows";
import { shownDate } from "../../shared/periods";
import { useLoans, type Loan } from "../api/debts";
import { shownRate } from "../texts";
import { DebtRowsSkeleton } from "./card-debts";
import { LoanForm } from "./loan-form";
import { LoanPaymentForm } from "./loan-payment-form";
import { SectionHeader } from "./section-header";

type RowProps = { book: Book; loan: Loan; headingRef: HeadingRef };

export function Loans({ book }: { book: Book }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <section aria-labelledby="emprestimos" className="space-y-4">
      <SectionHeader
        id="emprestimos"
        title="Empréstimos e financiamentos"
        headingRef={headingRef}
        action={
          <RecordSheet
            trigger={<NewButton>Novo empréstimo</NewButton>}
            title="Novo empréstimo"
            description={`Livro: ${bookLabel(book)}`}
            headingRef={headingRef}
          >
            {(close) => <LoanForm bookId={book.id} headingRef={headingRef} onClose={close} />}
          </RecordSheet>
        }
      >
        <p>
          Com taxa, o saldo é o valor de hoje das parcelas que faltam; o banco pode cobrar outro para quitar. Sem taxa, é
          a soma delas.
        </p>
      </SectionHeader>
      <FinanceBlock
        query={useLoans(book.id)}
        errorText="Não foi possível carregar os empréstimos."
        skeleton={<DebtRowsSkeleton />}
      >
        {({ data }) => {
          if (data.length === 0) return <p className="text-sm">Nenhum empréstimo.</p>;
          const open = data.filter(({ remaining_installments }) => remaining_installments > 0);
          const paidOff = data.filter(({ remaining_installments }) => remaining_installments === 0);
          return (
            <div className="space-y-4">
              {open.length === 0 && <p className="text-sm">Nenhum empréstimo em aberto.</p>}
              {open.length > 0 && (
                <ul className="divide-y rounded-xl border bg-card">
                  {open.map((loan) => (
                    <OpenLoan key={loan.id} book={book} loan={loan} headingRef={headingRef} />
                  ))}
                </ul>
              )}
              {paidOff.length > 0 && (
                <details className="group space-y-2">
                  <summary className="flex min-h-11 w-fit cursor-pointer list-none items-center gap-1 text-sm font-semibold [&::-webkit-details-marker]:hidden">
                    Quitados ({paidOff.length})
                    <ChevronDown aria-hidden className="size-4 group-open:rotate-180" />
                  </summary>
                  <ul className="divide-y rounded-xl border bg-card">
                    {paidOff.map((loan) => (
                      <li key={loan.id} className="px-4 py-2 text-sm">
                        <LoanName book={book} loan={loan} headingRef={headingRef} />
                        <p className="text-muted-foreground tabular-nums">
                          {paidText(loan)} · Parcela de <Money cents={loan.installment} />
                        </p>
                      </li>
                    ))}
                  </ul>
                </details>
              )}
            </div>
          );
        }}
      </FinanceBlock>
    </section>
  );
}

const paidText = ({ paid_installments, total_installments }: Loan) =>
  `${paid_installments} de ${total_installments} ${total_installments === 1 ? "parcela paga" : "parcelas pagas"}`;

function LoanName({ book, loan, headingRef }: RowProps) {
  return (
    <RecordSheet
      trigger={<RowButton>{loan.name}</RowButton>}
      title={loan.name}
      noticeName="Empréstimo"
      description={`Livro: ${bookLabel(book)}`}
      headingRef={headingRef}
    >
      {(close) => <LoanForm bookId={book.id} loan={loan} headingRef={headingRef} onClose={close} />}
    </RecordSheet>
  );
}

function OpenLoan({ book, loan, headingRef }: RowProps) {
  return (
    <li className="flex flex-col gap-3 px-4 py-3 text-sm md:flex-row md:items-center md:justify-between">
      <div className="min-w-0 space-y-1 tabular-nums">
        <LoanName book={book} loan={loan} headingRef={headingRef} />
        <p>
          Saldo devedor <Money cents={loan.outstanding} className="font-semibold" />
        </p>
        <p>{paidText(loan)}</p>
        <p>
          Parcela de <Money cents={loan.installment} />
        </p>
        <p>Próxima em {shownDate(loan.next_due_on)}</p>
        <p className="text-muted-foreground">
          {loan.monthly_rate ? `Taxa ${shownRate(loan.monthly_rate)} ao mês` : "Sem taxa informada"}
        </p>
      </div>
      <RecordSheet
        trigger={
          <Button
            variant="outline"
            className="h-11 max-md:w-full md:h-9"
            aria-label={`Registrar parcela paga de ${loan.name}`}
          >
            Registrar parcela paga
          </Button>
        }
        title={`Registrar parcela paga de ${loan.name}`}
        noticeName="Registrar parcela paga"
        description={`Livro: ${bookLabel(book)}`}
        headingRef={headingRef}
      >
        {(close) => <LoanPaymentForm bookId={book.id} loan={loan} headingRef={headingRef} onClose={close} />}
      </RecordSheet>
    </li>
  );
}
