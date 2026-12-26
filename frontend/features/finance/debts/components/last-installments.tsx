"use client";

import { useRef } from "react";
import Link from "next/link";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatMoney } from "@/components/shared/money";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { LastRecords } from "../../shared/components/last-records";
import { WriteFailure } from "../../shared/components/record-form";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useRecordAction } from "../../shared/components/use-record-action";
import { shownDate } from "../../shared/periods";
import { undoLoanPayment, useLoanPayments, type Loan } from "../api/debts";

export function LastInstallments({ bookId, loan, onClose }: { bookId: string; loan: Loan; onClose: () => void }) {
  const { element, act, error, unconfirmed, pending, reloadAndClose } = useRecordAction(onClose, "Dívidas");
  const { entriesOf } = useFinanceAddress();
  const failureRef = useRef<HTMLDivElement>(null);
  return (
    <div ref={element} className="space-y-6 border-t pt-6">
      <div ref={failureRef} tabIndex={-1} className="empty:hidden">
        {error && <WriteFailure error={error} unconfirmed={unconfirmed} onReload={reloadAndClose} />}
      </div>
      <LastRecords
        title="Últimas parcelas registradas"
        query={useLoanPayments(bookId, loan)}
        errorText="Não foi possível carregar as parcelas."
        emptyText="Nenhuma parcela registrada aqui."
      >
        {({ id, number, date, amount }, index) => (
          <>
            <div className="flex flex-wrap items-center justify-between gap-x-3">
              <div>
                <p>Parcela {number}</p>
                <p className="text-muted-foreground">
                  Paga em {shownDate(date)} · <Money cents={amount} />
                </p>
              </div>
              <Link
                href={entriesOf(bookId, date, loan.name)}
                className="inline-flex min-h-11 items-center text-primary underline underline-offset-4"
              >
                Ver lançamento<span className="sr-only"> da parcela {number}</span>
              </Link>
            </div>
            {index === 0 && (
              <ConfirmDialog
                trigger={
                  <Button type="button" variant="outline" className="h-11 w-full" aria-disabled={pending}>
                    Desfazer última parcela
                  </Button>
                }
                title="Desfazer a última parcela?"
                description={`O gasto de R$ ${formatMoney(amount)} será excluído e a parcela ${number} volta a ficar em aberto.`}
                confirmLabel="Desfazer parcela"
                onConfirm={() =>
                  void act({ name: "Desfazer parcela", run: () => undoLoanPayment(bookId, loan, id), done: "Parcela desfeita." })
                }
                headingRef={failureRef}
              />
            )}
          </>
        )}
      </LastRecords>
    </div>
  );
}
