"use client";

import { useEffect, useRef } from "react";
import Link from "next/link";
import { useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ChevronLeft, ChevronRight, ReceiptText } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { capitalize, shownDate } from "../../shared/periods";
import { cardUsageKey, useInvoice, type CardUsage, type Invoice } from "../api/invoices";
import { InvoiceAmount, InvoiceBadge } from "./invoice-amount";
import { InvoiceEntries } from "./invoice-entries";
import { PaymentSheet } from "./payment-sheet";
import { Payments } from "./payments";
import { invoiceDays, invoiceName } from "../../shared/invoice-texts";

export function InvoiceView({
  book,
  card,
  closingOn,
  inAddress,
  moved,
}: {
  book: Book;
  card: CardUsage;
  closingOn: string;
  inAddress: boolean;
  moved: boolean;
}) {
  const client = useQueryClient();
  const { href, setAddress } = useFinanceAddress();
  const query = useInvoice(book.id, card.id, closingOn);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const shown = useRef(moved ? undefined : closingOn);
  const settled = query.isPending || query.isPlaceholderData ? undefined : closingOn;
  const gone = query.error instanceof ApiError && query.error.status === 404;
  const { id: bookId } = book;

  useEffect(() => {
    if (!settled || shown.current === settled) return;
    shown.current = settled;
    headingRef.current?.focus();
  }, [settled]);

  useEffect(() => {
    if (!inAddress) void setAddress({ fatura: closingOn }, { history: "replace" });
  }, [inAddress, closingOn, setAddress]);

  useEffect(() => {
    if (gone) void client.invalidateQueries({ queryKey: cardUsageKey(bookId) });
  }, [gone, client, bookId]);

  const open = (fatura: string) => void setAddress({ fatura }, { history: "push" });
  const invoice = gone ? undefined : query.data;
  return (
    <section aria-labelledby="fatura-titulo" className="space-y-4">
      <div>
        <Link
          href={href("/financeiro/cartoes")}
          className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline"
        >
          <ArrowLeft className="size-4" aria-hidden />
          Todos os cartões
        </Link>
        <h2 ref={headingRef} id="fatura-titulo" tabIndex={-1} className="text-base font-semibold wrap-anywhere">
          {invoice ? `${card.name} · ${capitalize(invoiceName(invoice.summary))}` : card.name}
        </h2>
      </div>
      {gone ? (
        <EmptyState
          icon={ReceiptText}
          title="Fatura não encontrada"
          description="Este cartão não tem fatura com esse fechamento."
          action={
            <Button className="h-11 md:h-9" onClick={() => open(card.invoice.closing_on)}>
              Ver a fatura atual
            </Button>
          }
        />
      ) : (
        <FinanceBlock query={query} errorText="Não foi possível carregar a fatura." skeleton={<InvoiceSkeleton />}>
          {(data) => (
            <div className="space-y-6">
              <div className="grid grid-cols-2 gap-2 md:flex large-text:grid-cols-1">
                <Button variant="outline" className="h-11 md:h-9" onClick={() => open(data.previous.closing_on)}>
                  <ChevronLeft aria-hidden />
                  Fatura anterior
                </Button>
                <Button variant="outline" className="h-11 md:h-9" onClick={() => open(data.next.closing_on)}>
                  Próxima fatura
                  <ChevronRight aria-hidden />
                </Button>
                <Button asChild variant="outline" className="col-span-2 h-11 large-text:col-span-1 md:ml-auto md:h-9">
                  <Link href={href("/financeiro/lancamentos", { origem: `cartao-${card.id}`, novo: "1" })}>Lançar no cartão</Link>
                </Button>
              </div>
              <Summary book={book} invoice={data} headingRef={headingRef} />
              <InvoiceEntries
                book={book}
                entries={data.entries}
                isOpen={data.summary.status === "open"}
                headingRef={headingRef}
              />
            </div>
          )}
        </FinanceBlock>
      )}
    </section>
  );
}

function Summary({ book, invoice, headingRef }: { book: Book; invoice: Invoice; headingRef: HeadingRef }) {
  const { card, summary, payments } = invoice;
  const { closing_on, status, pending } = summary;
  return (
    <Card className="gap-4 p-4">
      <div className="space-y-2">
        <InvoiceBadge invoice={summary} />
        <InvoiceAmount invoice={summary} />
        <p className="text-sm text-muted-foreground tabular-nums">{invoiceDays(summary)}</p>
      </div>
      <PaymentSheet key={closing_on} book={book} invoice={invoice} headingRef={headingRef} />
      <Payments bookId={book.id} cardId={card.id} payments={payments} isPaid={status === "paid"} headingRef={headingRef} />
      {status === "open" && pending > 0 && (
        <p className="text-sm">Você pode registrar o pagamento depois do fechamento, em {shownDate(closing_on)}.</p>
      )}
    </Card>
  );
}

function InvoiceSkeleton() {
  return (
    <div className="space-y-4">
      <Skeleton className="h-11 w-full md:w-80" />
      <Skeleton className="h-40 w-full" />
      <Skeleton className="h-64 w-full" />
    </div>
  );
}
