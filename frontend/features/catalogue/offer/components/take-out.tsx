"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { failureText, isStale } from "@/components/shared/failure-text";
import { focusNext, rowAfter } from "@/components/shared/focus-next";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import type { DeskRow } from "@/components/shared/listing-copy/holds";
import { useDeskWrites } from "@/components/shared/listing-copy/use-desk";
import { changeNotSaved } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";

export const action = "h-auto min-h-11 justify-start whitespace-normal aria-disabled:opacity-50 md:min-h-9";

export function TakeOut({
  row,
  rowRef,
  headingRef,
}: {
  row: DeskRow;
  rowRef: React.RefObject<HTMLLIElement | null>;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { takeOut } = useDeskWrites();
  const [isPending, setPending] = useState(false);
  const isSending = useRef(false);
  const { closed, onClosed } = useWhenClosed();
  // The row may leave before the question does, and then the question gives the focus: to the same place as below.
  const landingRef = useRef<HTMLElement>(null);
  const { code, is_on_site, property_id: id } = row;

  async function send() {
    if (isSending.current) return;
    isSending.current = true;
    const place = rowRef.current;
    const next = (place && rowAfter(place)) ?? headingRef.current;
    landingRef.current = next;
    setPending(true);
    try {
      await Promise.all([takeOut(row), closed()]);
      dropDoubt(id);
      toast.success("Imóvel fora do catálogo.");
      focusNext(place, next);
    } catch (error) {
      if (!saidDoubt(error, id, "o imóvel saiu do catálogo", "confira na lista antes de repetir") && error instanceof Error) {
        toast.error(isStale(error) ? changeNotSaved : failureText(error));
      }
    } finally {
      isSending.current = false;
      setPending(false);
    }
  }

  const question =
    "Outros corretores deixam de ver agora. Pedidos sem resposta são cancelados e endereços liberados param de abrir.";
  return (
    <ConfirmDialog
      trigger={
        <Button variant="outline" className={action} aria-disabled={isPending}>
          {isPending ? "Tirando…" : "Tirar do catálogo"}{" "}
          <span className="sr-only">{code}</span>
        </Button>
      }
      title="Tirar este imóvel do catálogo?"
      description={is_on_site ? `${question} Ele continua no seu site.` : question}
      confirmLabel="Tirar do catálogo"
      onConfirm={() => void send()}
      onClosed={onClosed}
      onOpenChange={(open) => {
        if (open) landingRef.current = headingRef.current;
      }}
      headingRef={landingRef}
    />
  );
}
