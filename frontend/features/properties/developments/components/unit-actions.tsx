"use client";

import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText, isStale } from "@/components/shared/failure-text";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { changeNotSaved } from "@/components/shared/messages";
import { unitName } from "@/components/shared/property-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useUnitWrites, type Unit } from "../api/use-units";
import { situations, situationText } from "../unit-texts";

const actions = {
  check: { done: "Conferência de hoje anotada.", what: "a conferência foi anotada" },
  release: { done: "Reserva liberada.", what: "a reserva foi liberada" },
  sell: { done: "Unidade marcada como vendida.", what: "a unidade foi marcada como vendida" },
  undoSale: { done: "Venda desfeita.", what: "a venda foi desfeita" },
  remove: { done: "Unidade removida.", what: "a unidade foi removida" },
  restore: { done: "Unidade restaurada.", what: "a unidade foi restaurada" },
};
type Action = keyof typeof actions;

// Every write of a unit that has no form. `onDone` runs when the unit was read again.
export function useUnitActions(unit: Unit, onDone: () => void) {
  const writes = useUnitWrites(unit.development_id);
  const [pending, setPending] = useState<Action>();

  async function run(action: Action) {
    if (pending) return;
    setPending(action);
    const { done, what } = actions[action];
    const key = `${action}-${unit.id}`;
    try {
      await answered(key, writes[action](unit));
      toast.success(done);
    } catch (error) {
      if (saidDoubt(error, key, what, "confira a unidade antes de repetir")) return;
      if (error instanceof Error) toast.error(isStale(error) ? changeNotSaved : failureText(error));
    } finally {
      setPending(undefined);
      onDone();
    }
  }
  return { pending, run };
}

export function Situation({ unit }: { unit: Unit }) {
  return (
    <p className="flex flex-wrap items-center gap-2">
      <StatusBadge status={situations[unit.situation]} />
      <span className="text-muted-foreground tabular-nums">{situationText(unit)}</span>
    </p>
  );
}

type Actions = ReturnType<typeof useUnitActions>;

export function UnitButton({ children, unit, ...props }: React.ComponentProps<typeof Button> & { unit: Unit }) {
  return (
    <Button type="button" variant="outline" className="h-11 aria-disabled:opacity-50 md:h-9" {...props}>
      {children} <span className="sr-only">{unitName(unit)}</span>
    </Button>
  );
}

export function RunButton({
  unit,
  action,
  actions: { pending, run },
  children,
}: {
  unit: Unit;
  action: Action;
  actions: Actions;
  children: string;
}) {
  return (
    <UnitButton unit={unit} aria-disabled={pending !== undefined} onClick={() => void run(action)}>
      {pending === action ? "Salvando…" : children}
    </UnitButton>
  );
}

const questions = {
  release: {
    label: "Liberar",
    title: "Liberar a reserva?",
    description: "A unidade volta a ficar disponível aqui. Avise a construtora.",
  },
  sell: {
    label: "Marcar como vendida",
    title: "Marcar a unidade como vendida?",
    description: "Vale para venda feita por você ou por outra pessoa.",
  },
  remove: {
    label: "Remover",
    title: "Remover a unidade?",
    description: "Dá para restaurar em Unidades removidas.",
  },
};

export function AskButton({
  unit,
  action,
  actions: { pending, run },
  headingRef,
}: {
  unit: Unit;
  action: keyof typeof questions;
  actions: Actions;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { description, label, title } = questions[action];
  return (
    <ConfirmDialog
      trigger={
        <UnitButton unit={unit} aria-disabled={pending !== undefined}>
          {pending === action ? "Salvando…" : label}
        </UnitButton>
      }
      title={title}
      description={`${unitName(unit)}. ${description}`}
      confirmLabel={label}
      destructive={action === "remove"}
      onConfirm={() => void run(action)}
      headingRef={headingRef}
    />
  );
}
