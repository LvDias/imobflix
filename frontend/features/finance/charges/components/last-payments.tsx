"use client";

import Link from "next/link";
import { Money } from "@/components/shared/money-text";
import { LastRecords } from "../../shared/components/last-records";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate } from "../../shared/periods";
import { useLastPayments, type Charge, type ChargePayment } from "../api/charges";

export function LastPayments({
  charge,
  foldsOlder = false,
  undo,
}: {
  charge: Charge;
  foldsOlder?: boolean;
  undo?: (payment: ChargePayment) => React.ReactNode;
}) {
  const { entryAt } = useFinanceAddress();
  return (
    <LastRecords
      title="Últimos pagamentos"
      query={useLastPayments(charge)}
      errorText="Não foi possível carregar os pagamentos."
      emptyText="Nenhum pagamento registrado."
      olderTitle={foldsOlder ? "Pagamentos anteriores" : undefined}
    >
      {(payment, index) => (
        <>
          <div className="flex flex-wrap items-center justify-between gap-x-3">
            <div>
              <p>Vencimento de {shownDate(payment.due_date)}</p>
              <p className="text-muted-foreground">
                Pago em {shownDate(payment.date)} · <Money cents={payment.amount} />
              </p>
            </div>
            <Link
              href={entryAt(charge.book_id, payment.date, payment.entry_id)}
              className="inline-flex min-h-11 items-center text-primary underline underline-offset-4"
            >
              Ver lançamento{" "}<span className="sr-only">do vencimento de {shownDate(payment.due_date)}</span>
            </Link>
          </div>
          {index === 0 && undo?.(payment)}
        </>
      )}
    </LastRecords>
  );
}
