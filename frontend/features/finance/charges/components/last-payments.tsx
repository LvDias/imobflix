"use client";

import { useId, useRef } from "react";
import Link from "next/link";
import { CircleAlert } from "lucide-react";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useLastPayments, type Charge, type ChargePayment } from "../api/charges";
import { shownDate } from "../schedule";

export function LastPayments({
  charge,
  undo,
}: {
  charge: Charge;
  undo?: (payment: ChargePayment) => React.ReactNode;
}) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { href } = useFinanceAddress();
  const query = useLastPayments(charge);
  const entriesOf = ({ date }: ChargePayment) => {
    const [ano, mes] = date.split("-");
    return href("/financeiro/lancamentos", { livro: charge.book_id, ano, mes: String(Number(mes)), busca: charge.name });
  };
  return (
    <section aria-labelledby={id} aria-busy={query.isPending} className="space-y-2 text-sm">
      <h3 id={id} ref={headingRef} tabIndex={-1} className="font-semibold">
        Últimos pagamentos
      </h3>
      {query.isPending && (
        <>
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-10 w-full" />
        </>
      )}
      {query.isLoadingError && (
        <div role="alert" className="flex flex-wrap items-center gap-2">
          <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
          Não foi possível carregar os pagamentos.
          <Button
            type="button"
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              headingRef.current?.focus();
              void query.refetch();
            }}
          >
            Tentar novamente
          </Button>
        </div>
      )}
      {query.data?.length === 0 && <p className="text-muted-foreground">Nenhum pagamento registrado.</p>}
      {query.data && query.data.length > 0 && (
        <ul className="divide-y">
          {query.data.map((payment, index) => (
            <li key={payment.id} className="space-y-1 py-2">
              <div className="flex flex-wrap items-center justify-between gap-x-3">
                <div>
                  <p>Vencimento de {shownDate(payment.due_date)}</p>
                  <p className="text-muted-foreground">
                    Pago em {shownDate(payment.date)} · <Money cents={payment.amount} />
                  </p>
                </div>
                <Link
                  href={entriesOf(payment)}
                  className="inline-flex min-h-11 items-center text-primary underline-offset-4 hover:underline"
                >
                  Ver lançamento<span className="sr-only"> do vencimento de {shownDate(payment.due_date)}</span>
                </Link>
              </div>
              {index === 0 && undo?.(payment)}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
