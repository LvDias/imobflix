"use client";

import { CalendarClock } from "lucide-react";
import Link from "next/link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useErasures } from "@/features/customers/shared/api/use-erasures";
import { erasedItem, erasureHeadingId } from "@/features/customers/shared/components/erasure-status";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { ClosingQuestion, ItemsQuestion } from "./closing-question";
import { ErasureActions, ErasureDetails } from "./erasure-request";
import { ErasureSheet, useErasureSheet } from "./erasure-sheets";

// At the top of the record: a term may be running, so a failure is not silent either.
export function ErasureNotices({ contactId }: { contactId: string }) {
  const query = useErasures({ contact_id: contactId, status: "open" });
  const sheet = useErasureSheet();
  const rows = query.data?.data ?? [];
  return (
    <>
      {query.isError && (
        <LoadFailure
          retrying={query.isFetching}
          onRetry={() => {
            document.querySelector("h1")?.focus();
            void query.refetch();
          }}
        >
          Não foi possível verificar se há pedidos para apagar dados deste cliente.
        </LoadFailure>
      )}
      <ErasureSheet {...sheet} rows={rows} />
      {rows.map((request) => (
        <Alert key={request.id} role="note">
          <CalendarClock className={request.can_contest || request.can_attach || request.can_answer_closing || request.items_waiting_since ? "text-warning!" : undefined} aria-hidden />
          <AlertDescription className="w-full max-w-none min-w-0 justify-items-stretch gap-3 text-foreground">
            <h2 id={erasureHeadingId(request.id)} tabIndex={-1} className="font-semibold wrap-anywhere">
              Pedido para apagar {erasedItem(request)}
            </h2>
            <ErasureDetails request={request} />
            <ClosingQuestion request={request} onAct={sheet.show} />
            <ItemsQuestion request={request} onAct={sheet.show} />
            <div className="flex flex-col gap-2 empty:hidden md:flex-row md:flex-wrap md:items-start">
              <ErasureActions request={request} onAct={sheet.show} />
            </div>
          </AlertDescription>
        </Alert>
      ))}
      {query.data && query.data.meta.total > rows.length && (
        <Link href="/clientes/apagamentos" className="inline-flex min-h-11 items-center text-sm text-primary underline">
          Ver todos os pedidos para apagar dados
        </Link>
      )}
    </>
  );
}
