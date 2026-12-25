"use client";

import { Circle, CircleAlert } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useCurrentMember } from "../api/use-members";
import { DealLink } from "./deal-link";
import { dueText, isLate } from "./dates";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { useFollowUps, type FollowUp } from "./follow-ups";
import { CallLink } from "./reach-links";

export function FollowUpItem({
  followUp,
  headingRef,
  handOver = false,
  reach = false,
  removable = true,
}: {
  followUp: FollowUp;
  handOver?: boolean;
  // Where the customer is not on the page, to write and to call from here.
  reach?: boolean;
  // Not where the list is only the work of the day.
  removable?: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const reader = useCurrentMember();
  const { open, remove } = useFollowUps();
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { action, assignee, contact, deal, due_on } = followUp;

  function start(kind: "edit" | "complete" | "handOver", button: HTMLElement) {
    const next = rowRef.current && rowAfter(rowRef.current);
    open({ kind, followUp }, () => {
      const target = button.isConnected ? button : next?.isConnected ? next : headingRef.current;
      target?.focus();
    });
  }

  async function confirmRemoval() {
    const row = rowRef.current;
    if (!row) return;
    landingRef.current = rowAfter(row) ?? headingRef.current;
    try {
      await remove(followUp);
    } catch (error) {
      if (error instanceof Error) toast.error(failureText(error));
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-3">
      <div className="min-w-0 space-y-1 text-sm">
        <p className="text-base font-semibold wrap-anywhere md:text-sm">{action}</p>
        <p className="flex flex-wrap items-center gap-x-2">
          {isLate(followUp) && (
            <span className="inline-flex items-center gap-1 font-semibold text-destructive">
              <CircleAlert className="size-4" aria-hidden />
              Atrasado
            </span>
          )}
          <time dateTime={due_on} className="tabular-nums">
            {dueText(followUp)}
          </time>
        </p>
        <p className="flex flex-wrap gap-x-3 gap-y-2">
          {contact.access === "deal" ? (
            <span className="wrap-anywhere">{contact.name}</span>
          ) : (
            <Link href={`/clientes/${contact.id}`} className="text-primary underline wrap-anywhere">
              {contact.name}
            </Link>
          )}
          {deal && <DealLink deal={deal} />}
        </p>
        {!reader.isPending && (!assignee || assignee.id !== reader.id) && (
          <p className="text-muted-foreground wrap-anywhere">
            {assignee ? `Responsável: ${assignee.name}` : "Sem responsável"}
          </p>
        )}
      </div>
      <div className="flex flex-wrap gap-2 max-md:*:flex-1">
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          aria-label={`Concluir: ${action}`}
          onClick={(event) => start("complete", event.currentTarget)}
        >
          <Circle aria-hidden />
          Concluir
        </Button>
        {reach && contact.whatsapp && (
          <>
            <WhatsappLink
              phone={contact.whatsapp}
              name={contact.name}
              shown="WhatsApp"
              variant="outline"
              className="h-11 md:h-9"
            />
            <CallLink phone={contact.whatsapp} name={contact.name} />
          </>
        )}
        {handOver && (
          <Button
            variant="outline"
            type="button"
            className="h-11 md:h-9"
            aria-label={`Passar para…: ${action}`}
            onClick={(event) => start("handOver", event.currentTarget)}
          >
            Passar para…
          </Button>
        )}
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          aria-label={`Editar: ${action}`}
          onClick={(event) => start("edit", event.currentTarget)}
        >
          Editar
        </Button>
        {removable && (
          <ConfirmDialog
            trigger={
              <Button variant="outline" type="button" className="h-11 md:h-9" aria-label={`Remover: ${action}`}>
                Remover
              </Button>
            }
            title="Remover este follow-up?"
            description={`“${action}”. Data: ${dueText(followUp)}. ${
              assignee ? "Depois de remover, você tem alguns segundos para desfazer." : "Não dá para desfazer."
            }`}
            confirmLabel="Remover"
            onConfirm={() => void confirmRemoval()}
            headingRef={landingRef}
          />
        )}
      </div>
    </li>
  );
}
