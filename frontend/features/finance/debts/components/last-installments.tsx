"use client";

import { useEffect, useEffectEvent, useRef } from "react";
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

export function LastInstallments({
  bookId,
  loan,
  unsaved,
  outdatedId,
  onOutdated,
  onClose,
}: {
  bookId: string;
  loan: Loan;
  // The form has changes that are not saved: nothing is undone until they are.
  unsaved: boolean;
  // Of the text that says that the form cannot be saved any more, and when that happens.
  outdatedId: string;
  onOutdated: () => void;
  onClose: () => void;
}) {
  const { element, act, error, unconfirmed, pending, reloadAndClose, isOutdated } = useRecordAction(onClose, "Dívidas", unsaved);
  const held = unsaved || isOutdated;
  const tellOutdated = useEffectEvent(() => onOutdated());
  useEffect(() => {
    if (isOutdated) tellOutdated();
  }, [isOutdated]);
  const { entryAt } = useFinanceAddress();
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
        {({ id, number, entry_id, date, amount }, index) => (
          <>
            <div className="flex flex-wrap items-center justify-between gap-x-3">
              <div>
                <p>Parcela {number}</p>
                <p className="text-muted-foreground">
                  Paga em {shownDate(date)} · <Money cents={amount} />
                </p>
              </div>
              <Link
                href={entryAt(bookId, date, entry_id)}
                className="inline-flex min-h-11 items-center text-primary underline underline-offset-4"
              >
                Ver lançamento<span className="sr-only"> da parcela {number}</span>
              </Link>
            </div>
            {index === 0 && !held && (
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
      {held && (
        <p id={outdatedId} className="text-sm text-muted-foreground">
          {isOutdated
            ? "O empréstimo mudou, e o que você digitou não pode mais ser salvo aqui. Copie o que precisar, feche e confira em Dívidas."
            : "Salve ou cancele as mudanças para desfazer uma parcela registrada."}
        </p>
      )}
    </div>
  );
}
