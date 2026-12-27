"use client";

import { Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useFollowUps } from "@/features/customers/shared/components/follow-ups";
import { dayText } from "./calendar-days";

// Without a button: the press was in an empty place of the grid.
export function useNewAt(landingRef: React.RefObject<HTMLElement | null>) {
  const { open } = useFollowUps();
  return (due_on: string, due_time?: string, button?: HTMLElement) =>
    open({ kind: "create", start: { due_on, due_time } }, () =>
      (button?.isConnected ? button : landingRef.current)?.focus({ preventScroll: true }),
    );
}

export function NewOfDayButton({
  day,
  landingRef,
  children,
}: {
  day: string;
  landingRef: React.RefObject<HTMLElement | null>;
  children?: React.ReactNode;
}) {
  const newAt = useNewAt(landingRef);
  return (
    <Button
      variant={children ? "outline" : "ghost"}
      className={children ? "h-11 md:h-9" : "h-11 w-full min-w-0 px-1 md:h-7"}
      aria-label={`Novo follow-up em ${dayText(day)}`}
      onClick={({ currentTarget }) => newAt(day, undefined, currentTarget)}
    >
      <Plus aria-hidden />
      {children}
    </Button>
  );
}
