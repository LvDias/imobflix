"use client";

import { useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { bookLabel } from "../../shared/components/book-picker";
import { BlockSkeleton } from "../../shared/components/finance-block";
import { focusHeadingIfLost, RecordSheet, type HeadingRef } from "../../shared/components/record-sheet";
import { capitalize } from "../../shared/periods";
import { entryStatuses } from "../../shared/statuses";
import { moveEntry, useEntryInvoice, type Entry, type InvoicePeriod } from "../api/invoices";
import { EntryAmount, installmentText } from "./entry-amount";
import { actionFailure, invoiceDays, invoiceName, shortDate } from "./texts";

export function EntrySheet({
  book,
  entry,
  trigger,
  headingRef,
}: {
  book: Book;
  entry: Entry;
  trigger: React.ReactElement;
  headingRef: HeadingRef;
}) {
  const { category, subcategory, note } = entry;
  const installment = installmentText(entry);
  return (
    <RecordSheet trigger={trigger} title={entry.description} description={`Livro: ${bookLabel(book)}`} headingRef={headingRef}>
      {(close) => (
        <>
          <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2 text-sm">
            <Fact label="Valor">
              <EntryAmount entry={entry} />
            </Fact>
            <Fact label="Data da compra">{shortDate(entry.date)}</Fact>
            <Fact label="Categoria">{[category.name, subcategory?.name].filter(Boolean).join(" · ")}</Fact>
            {installment && <Fact label="Parcela">{installment}</Fact>}
            <Fact label="Situação">
              <StatusBadge status={entryStatuses[entry.status]} />
            </Fact>
            {note && <Fact label="Observação">{note}</Fact>}
          </dl>
          <InvoiceOfEntry bookId={book.id} entry={entry} headingRef={headingRef} onMoved={close} />
        </>
      )}
    </RecordSheet>
  );
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="wrap-anywhere whitespace-pre-line tabular-nums">{children}</dd>
    </>
  );
}

function fixedText({ invoice_payment_id, has_hidden_side }: Entry) {
  if (has_hidden_side) return "Só quem tem acesso aos dois livros pode alterar.";
  if (invoice_payment_id) return "Esta fatura está paga. Desfaça o pagamento para alterar.";
  return "Este lançamento não pode mudar de fatura.";
}

function InvoiceOfEntry({
  bookId,
  entry,
  headingRef,
  onMoved,
}: {
  bookId: string;
  entry: Entry;
  headingRef: HeadingRef;
  onMoved: () => void;
}) {
  const client = useQueryClient();
  const query = useEntryInvoice(bookId, entry.id);
  const element = useRef<HTMLElement>(null);
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const move = useMutation({
    mutationFn: ({ closing_on }: InvoicePeriod) => moveEntry(bookId, entry.id, closing_on),
    onSuccess: async (_, target) => {
      toast.success(`Movido para a ${invoiceName(target)}.`);
      onMoved();
      await reload();
      focusHeadingIfLost(headingRef);
    },
    onError: async (error) => {
      const closed = !element.current || element.current.closest("[data-state=closed]") !== null;
      if (closed) toast.error(actionFailure(error));
      await reload();
    },
  });

  if (query.isPending) {
    return (
      <BlockSkeleton>
        <Skeleton className="h-32 w-full" />
      </BlockSkeleton>
    );
  }
  if (!query.data) {
    return (
      <ErrorState
        description="Não foi possível carregar a fatura."
        retrying={query.isFetching}
        onRetry={() => void query.refetch()}
      />
    );
  }
  const { current, previous, next } = query.data;
  const button = (target: InvoicePeriod | null | undefined, label: string) =>
    target && (
      <Button
        variant="outline"
        className="h-11 w-full"
        aria-disabled={move.isPending}
        onClick={() => {
          if (!move.isPending) move.mutate(target);
        }}
      >
        {move.isPending && move.variables === target ? "Movendo…" : label}
      </Button>
    );
  return (
    <section ref={element} aria-labelledby="lancamento-fatura" className="space-y-3 border-t pt-6">
      <div>
        <h3 id="lancamento-fatura" className="text-base font-semibold">
          {capitalize(invoiceName(current))}
        </h3>
        <p className="text-sm text-muted-foreground tabular-nums">{invoiceDays(current)}</p>
      </div>
      {move.error && (
        <div key={move.submittedAt} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{actionFailure(move.error)}</FormAlert>
        </div>
      )}
      {button(previous, "Mover para a fatura anterior")}
      {button(next, "Mover para a próxima fatura")}
      <p className="text-sm text-muted-foreground">
        {previous || next
          ? "Use se o banco colocou a compra em outra fatura. O mês do gasto não muda."
          : fixedText(entry)}
      </p>
    </section>
  );
}
