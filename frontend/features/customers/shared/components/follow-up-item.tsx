"use client";

import { Circle, CircleAlert, Clock, MapPin, MessageCircle, Pencil, Phone, UserRound } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Button } from "@/components/ui/button";
import { useCurrentMember } from "../api/use-members";
import { usePropertyAccess } from "../api/use-property-access";
import { DealLink } from "./deal-link";
import { dueText, hasPassedToday, isLate } from "./dates";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { useFollowUps, type FollowUp } from "./follow-ups";
import { CallLink } from "./reach-links";
import { placeOf } from "./visit-text";

// Only "Concluir", which the row is for, has a background.
const quiet = { variant: "ghost", className: "h-11 md:h-9" } as const;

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
  // Inside "Editar". Not where the list is only the work of the day.
  removable?: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const reader = useCurrentMember();
  const { open, remove } = useFollowUps();
  const rowRef = useRef<HTMLLIElement>(null);
  const landingRef = useRemovalLanding();
  const { action, assignee, contact, deal, due_on, visit } = followUp;
  const { canRead } = usePropertyAccess();

  function start(kind: "edit" | "complete" | "handOver", button: HTMLElement) {
    const next = rowRef.current && rowAfter(rowRef.current);
    open({ kind, followUp, onRemove: removable ? () => void confirmRemoval() : undefined }, () => {
      const target = button.isConnected ? button : next?.isConnected ? next : headingRef.current;
      target?.focus();
    });
  }

  async function confirmRemoval() {
    // The list may have been read again behind the sheet, and this row be gone: then the sheet gives the focus back.
    if (rowRef.current) landingRef.current = rowAfter(rowRef.current) ?? headingRef.current;
    try {
      await remove(followUp);
    } catch (error) {
      if (error instanceof Error) toast.error(failureText(error));
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-3">
      {/* Beside the text, so that it does not ask for a second row of buttons. */}
      <div className="flex items-start justify-between gap-3 large-text:flex-col">
        <div className="min-w-0 flex-1 space-y-1 text-sm">
          <p className="text-base font-semibold wrap-anywhere md:text-sm">{visit ? placeOf(action) : action}</p>
          <p className="flex flex-wrap items-center gap-x-2">
            {visit && (
              <span className="inline-flex items-center gap-1 font-semibold">
                <MapPin className="size-4" aria-hidden />
                Visita
              </span>
            )}
            {isLate(followUp) && (
              <span className="inline-flex items-center gap-1 font-semibold text-destructive">
                <CircleAlert className="size-4" aria-hidden />
                Atrasado
              </span>
            )}
            {hasPassedToday(followUp) && (
              <span className="inline-flex items-center gap-1 font-semibold text-warning">
                <Clock className="size-4" aria-hidden />
                Passou da hora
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
            {visit?.property_id && visit.property_code && canRead && (
              <Link href={`/imoveis/${visit.property_id}`} className="text-primary underline wrap-anywhere">
                Ver imóvel {visit.property_code}
              </Link>
            )}
          </p>
          {visit?.note && <p className="whitespace-pre-line wrap-anywhere">{visit.note}</p>}
          {!reader.isPending && (!assignee || assignee.id !== reader.id) && (
            <p className="text-muted-foreground wrap-anywhere">
              {assignee ? `Responsável: ${assignee.name}` : "Sem responsável"}
            </p>
          )}
        </div>
        <Button
          {...quiet}
          type="button"
          aria-label={`Editar: ${action}`}
          onClick={(event) => start("edit", event.currentTarget)}
        >
          <Pencil aria-hidden />
          Editar
        </Button>
      </div>
      {/* The three of a follow-up in one row, from 360 px. */}
      <div className="flex flex-wrap gap-1 max-md:*:flex-1 max-md:*:gap-1.5 max-md:*:has-[>svg]:px-1.5 md:gap-2">
        <Button
          variant="secondary"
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
              icon={<MessageCircle aria-hidden />}
              {...quiet}
            />
            <CallLink phone={contact.whatsapp} name={contact.name} icon={<Phone aria-hidden />} {...quiet} />
          </>
        )}
        {handOver && (
          <Button
            {...quiet}
            type="button"
            aria-label={`Passar para…: ${action}`}
            onClick={(event) => start("handOver", event.currentTarget)}
          >
            <UserRound aria-hidden />
            Passar para…
          </Button>
        )}
      </div>
    </li>
  );
}
