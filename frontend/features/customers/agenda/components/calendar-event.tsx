"use client";

import { Cake, CalendarCheck, Check, CircleAlert, Clock, MapPin } from "lucide-react";
import Link from "next/link";
import { Fragment } from "react";
import { toast } from "sonner";
import { cn } from "cn";
import { failureText } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { useCurrentMember } from "@/features/customers/shared/api/use-members";
import { hasPassedToday, isLate } from "@/features/customers/shared/components/dates";
import { useFollowUps } from "@/features/customers/shared/components/follow-ups";
import { placeOf } from "@/features/customers/shared/components/visit-text";
import { dayText, type CalendarEvent } from "./calendar-days";

type FollowUp = Extract<CalendarEvent, { kind: "follow-up" }>["followUp"];

function stateOf(followUp: FollowUp) {
  if (followUp.is_completed) {
    return { text: followUp.visit ? "Encerrada" : "Concluído", icon: Check, className: "text-muted-foreground" };
  }
  if (isLate(followUp)) return { text: "Atrasado", icon: CircleAlert, className: "text-destructive" };
  if (hasPassedToday(followUp)) return { text: "Passou da hora", icon: Clock, className: "text-warning" };
  return undefined;
}

const cardClass =
  "flex h-11 w-full min-w-0 items-center gap-1 rounded-md border bg-card px-1.5 text-left text-xs text-card-foreground transition-colors duration-150 ease-out hover:bg-accent hover:text-accent-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

export function EventCard({
  event,
  isTall = false,
  landingRef,
}: {
  event: CalendarEvent;
  // In the grid of hours: two lines.
  isTall?: boolean;
  // Takes the focus when this one is gone, or in another day.
  landingRef: React.RefObject<HTMLElement | null>;
}) {
  const className = cn(cardClass, !isTall && "md:h-7");
  if (event.kind === "birthday") {
    const { id, name, birthday_on } = event.birthday;
    const text = `Aniversário: ${name}`;
    return (
      <Link href={`/clientes/${id}`} className={className} aria-label={`${text}, ${dayText(birthday_on)}`}>
        <Cake className="size-3.5 shrink-0" aria-hidden />
        <span className="truncate">{text}</span>
      </Link>
    );
  }
  return <FollowUpCard followUp={event.followUp} time={event.time} isTall={isTall} landingRef={landingRef} className={className} />;
}

function FollowUpCard({
  followUp,
  time,
  isTall,
  landingRef,
  className,
}: {
  followUp: FollowUp;
  time: string | null;
  isTall: boolean;
  landingRef: React.RefObject<HTMLElement | null>;
  className: string;
}) {
  const reader = useCurrentMember();
  const { open, remove } = useFollowUps();
  const goneRef = useRemovalLanding();
  const { action, assignee, contact, deal, due_on, visit } = followUp;
  const state = stateOf(followUp);
  const Kind = visit ? MapPin : CalendarCheck;
  const text = visit ? `Visita: ${placeOf(action)}` : action;
  const isOfAnother = !reader.isPending && assignee?.id !== reader.id;
  // First what is on the screen, in the same order: who speaks to the page says what is read there.
  const label = [
    time,
    state?.text,
    text,
    contact.name,
    !visit && "Follow-up",
    isOfAnother && (assignee ? `Responsável: ${assignee.name}` : "Sem responsável"),
    dayText(due_on),
  ];
  const lines = isTall
    ? [[time, state?.text], [text, contact.name]]
    : [[time, state?.text, text, contact.name]];
  const content = (
    <>
      <Kind className="size-3.5 shrink-0" aria-hidden />
      {state && <state.icon className={cn("size-3.5 shrink-0", state.className)} aria-hidden />}
      <span className="min-w-0 flex-1">
        {lines.map((parts, index) => (
          <Fragment key={index}>
            {index > 0 && " "}
            <span
              className={cn("block truncate tabular-nums", index === 0 && state?.className, followUp.is_completed && "line-through")}
            >
              {parts.filter(Boolean).join(" · ")}
            </span>
          </Fragment>
        ))}
      </span>
    </>
  );
  const shared = { className, "aria-label": label.filter(Boolean).join(", ") };

  if (followUp.is_completed) {
    return (
      <Link {...shared} href={deal ? `/negocios/${deal.id}` : `/clientes/${contact.id}`}>
        {content}
      </Link>
    );
  }

  async function confirmRemoval() {
    try {
      await remove(followUp);
    } catch (error) {
      if (error instanceof Error) toast.error(failureText(error));
    }
  }

  return (
    <button
      {...shared}
      type="button"
      onClick={({ currentTarget: button }) => {
        goneRef.current = landingRef.current;
        open({ kind: "edit", followUp, onRemove: () => void confirmRemoval() }, () =>
          (button.isConnected ? button : landingRef.current)?.focus(),
        );
      }}
    >
      {content}
    </button>
  );
}
