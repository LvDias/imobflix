"use client";

import { useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { Fold } from "@/components/shared/fold";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed, useAfterSuccess } from "@/components/shared/form-sheet";
import { dropDoubt } from "@/components/shared/lasting-notice";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { sayActionFailure } from "../action-doubt";
import { moveEntry, useEntryInvoice, type Entry, type InvoicePeriod } from "../api/entry-invoice";
import { invoiceDays, invoiceName } from "@/components/shared/invoice";
import { actionFailure } from "../invoice-texts";
import { capitalize } from "../periods";
import { BlockSkeleton } from "./finance-block";
import { focusHeadingIfLost, type HeadingRef } from "./record-sheet";

function fixedText({ invoice_payment_id, has_hidden_side }: Entry) {
  if (has_hidden_side) return "Só quem tem acesso aos dois livros pode alterar.";
  if (invoice_payment_id) return "Esta fatura está paga. Desfaça o pagamento para alterar.";
  return "Este lançamento não pode mudar de fatura.";
}

export function InvoiceOfEntry({
  bookId,
  entry,
  headingRef,
  onMoved,
  unsaved = false,
  folded = false,
}: {
  bookId: string;
  entry: Entry;
  headingRef: HeadingRef;
  onMoved: () => void;
  unsaved?: boolean;
  // In a form, where moving is the rare thing to do.
  folded?: boolean;
}) {
  const client = useQueryClient();
  const query = useEntryInvoice(bookId, entry.id);
  const element = useRef<HTMLElement>(null);
  const [isOpen, setOpen] = useState(false);
  const afterSuccess = useAfterSuccess();
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const lost = (target: InvoicePeriod) => [`o lançamento mudou para a ${invoiceName(target)}`, "confira a fatura dele antes de repetir"] as const;
  const move = useMutation({
    mutationFn: ({ closing_on }: InvoicePeriod) => moveEntry(bookId, entry.id, closing_on),
    onSuccess: async (_, target) => {
      dropDoubt(entry.id);
      toast.success(`Movido para a ${invoiceName(target)}.`);
      afterSuccess(onMoved, onMoved);
      await reload();
      focusHeadingIfLost(headingRef);
    },
    onError: async (error, target) => {
      const closed = !element.current || element.current.closest("[data-state=closed]") !== null;
      if (closed) sayActionFailure(entry.id, error, actionFailure(error), ...lost(target));
      await reload();
    },
  });

  // The line may have been closed while it was moving, and the refusal is inside.
  const [seen, setSeen] = useState<Error | null>(null);
  if (move.error && move.error !== seen) {
    setSeen(move.error);
    setOpen(true);
  }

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
        type="button"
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
  const helpText = () => {
    if (!previous && !next) return fixedText(entry);
    if (unsaved) return "Salve ou cancele as mudanças para mover de fatura.";
    return "Use se o banco colocou a compra em outra fatura. O mês do gasto não muda.";
  };
  const moving = (
    <>
      {move.error && (
        <div key={move.submittedAt} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{isUnconfirmed(move.error) && move.variables ? maybeDone(move.error, ...lost(move.variables)) : actionFailure(move.error)}</FormAlert>
        </div>
      )}
      {!unsaved && button(previous, "Mover para a fatura anterior")}
      {!unsaved && button(next, "Mover para a próxima fatura")}
      <p className="text-sm text-muted-foreground">{helpText()}</p>
    </>
  );
  if (folded) {
    return (
      <section ref={element} aria-label={capitalize(invoiceName(current))}>
        <Fold
          title={capitalize(invoiceName(current))}
          summary={previous || next ? `${invoiceDays(current)} · Mover de fatura` : invoiceDays(current)}
          isOpen={isOpen}
          onToggle={() => setOpen(!isOpen)}
        >
          {moving}
        </Fold>
      </section>
    );
  }
  return (
    <section ref={element} aria-labelledby="lancamento-fatura" className="space-y-3 border-t pt-6">
      <div>
        <h3 id="lancamento-fatura" className="text-base font-semibold">
          {capitalize(invoiceName(current))}
        </h3>
        <p className="text-sm text-muted-foreground tabular-nums">{invoiceDays(current)}</p>
      </div>
      {moving}
    </section>
  );
}
