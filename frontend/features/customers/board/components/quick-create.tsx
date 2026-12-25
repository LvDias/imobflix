"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import type { z } from "zod";
import { maybeDone } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { LeaveDialog } from "@/components/shared/leave-dialog";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { findMatches } from "@/features/customers/shared/api/contacts";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { OwnershipField, useOwnershipStart } from "@/features/customers/shared/components/ownership-field";
import { dealMayExist, PossibleMatches, usePossibleMatches } from "@/features/customers/shared/components/possible-matches";
import { toOwnership } from "@/features/customers/shared/schemas/ownership";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { TermsChanged } from "@/components/shared/terms-watch";
import { createDeal, useRefreshDeals } from "../api/use-deals";
import { personSchema } from "../schemas/deal";

export type OnCreated = (deal: { id: string }) => Promise<{ hidden: boolean }>;

export function QuickCreate({ stage, onCreated }: { stage: Stage; onCreated: OnCreated }) {
  const [adding, setAdding] = useState(false);
  const [created, setCreated] = useState("");
  const buttonRef = useRef<HTMLButtonElement>(null);
  const returning = useRef(false);

  return (
    <>
      {adding ? (
        <QuickForm
          stage={stage}
          onCreated={async (deal, name) => {
            const { hidden } = await onCreated(deal);
            setCreated(hidden ? "" : `Negócio de ${name} criado em ${stage.name}.`);
          }}
          onClose={() => {
            returning.current = true;
            setCreated("");
            setAdding(false);
          }}
        />
      ) : (
        <Button
          ref={(node) => {
            buttonRef.current = node;
            if (node && returning.current) node.focus();
            returning.current = false;
          }}
          variant="outline"
          className="h-11 w-full md:h-9"
          aria-label={`Adicionar negócio em ${stage.name}`}
          onClick={() => setAdding(true)}
        >
          <Plus aria-hidden />
          Adicionar negócio
        </Button>
      )}
      <p role="status" className="sr-only">
        {created}
      </p>
    </>
  );
}

function QuickForm({
  stage,
  onCreated,
  onClose,
}: {
  stage: Stage;
  onCreated: (deal: { id: string }, name: string) => Promise<void>;
  onClose: () => void;
}) {
  const [round, setRound] = useState(0);
  const [failure, setFailure] = useState<Error>();
  const [mayExist, setMayExist] = useState(false);
  const [asking, setAsking] = useState(false);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const saidLate = useLateFailure(mayBeSaved("Adicionar negócio", "Confira em Negócios antes de repetir."), {
    name: "Adicionar negócio",
  });
  const refresh = useRefreshDeals();
  const { matches, clear, isNew } = usePossibleMatches(findMatches);
  const form = useForm<z.input<typeof personSchema>>({
    resolver: zodResolver(personSchema),
    defaultValues: { name: "", whatsapp: "", ownership: useOwnershipStart() },
  });
  const { control, formState, register, reset, setFocus } = form;
  const { errors, isDirty, isSubmitting } = formState;

  useEffect(() => {
    if (round > 0) setFocus("name");
  }, [round, setFocus]);

  const save = (choice?: { id: string; name: string } | "new") =>
    form.handleSubmit(async (person) => {
      setFailure(undefined);
      try {
        if (!choice && !(await isNew(person))) return;
        const chosen = typeof choice === "object" ? choice : undefined;
        const customer = chosen ? { contact_id: chosen.id } : { ...person, ownership: toOwnership(person.ownership) };
        const deal = await createDeal({ ...customer, stage_id: stage.id, intent: "buy" });
        clear();
        reset();
        setMayExist(false);
        setRound((current) => current + 1);
        await onCreated(deal, chosen?.name ?? person.name);
      } catch (error) {
        if (error instanceof Error && isUnconfirmed(error)) {
          // The next try looks again for the person, who may have been registered now.
          clear();
          setMayExist(true);
          void refresh();
        }
        if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      }
    });

  function cancel() {
    if (isDirty) setAsking(true);
    else leave();
  }

  function leave() {
    // A search still on its way creates nothing after this.
    clear();
    onClose();
  }

  return (
    <>
      <form
        noValidate
        aria-label={`Adicionar negócio em ${stage.name}`}
        className="space-y-3 rounded-lg border bg-background p-3"
        onSubmit={(event) => {
          event.preventDefault();
          if (!isSubmitting) void save()();
        }}
        onKeyDown={(event) => {
          if (event.key !== "Escape") return;
          event.preventDefault();
          cancel();
        }}
      >
        {failure && (
          <SaveFailure
            error={failure}
            unconfirmed={maybeDone(failure, "o negócio foi criado", "procure em Negócios antes de adicionar de novo")}
          />
        )}
        <FormField label="Nome" error={errors.name?.message}>
          {(field) => (
            <Input
              {...field}
              {...register("name", { onChange: clear })}
              autoComplete="off"
              autoFocus
            />
          )}
        </FormField>
        <Controller
          control={control}
          name="whatsapp"
          render={({ field: { onChange, ...field } }) => (
            <InternationalPhoneField
              key={round}
              {...field}
              error={errors.whatsapp?.message}
              onChange={(phone) => {
                clear();
                onChange(phone);
              }}
            />
          )}
        />
        <OwnershipField control={control} />
        <PossibleMatches
          matches={matches}
          pending={isSubmitting}
          notice={mayExist ? `O negócio também ${dealMayExist}` : undefined}
          onUse={(match) => void save(match)()}
          onCreateAnyway={() => void save("new")()}
        />
        <TermsChanged dirty={isDirty} />
        <div className="flex flex-wrap gap-2 *:flex-1">
          <Button type="submit" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isSubmitting}>
            {isSubmitting ? "Adicionando…" : "Adicionar"}
          </Button>
          <Button ref={cancelRef} variant="outline" type="button" className="h-11 md:h-9" onClick={cancel}>
            Cancelar
          </Button>
        </div>
      </form>
      <LeaveDialog
        open={asking}
        onStay={() => setAsking(false)}
        onLeave={leave}
        fallbackFocus={cancelRef}
        title="Descartar o que você digitou?"
        description="O que você digitou será perdido."
        leaveLabel="Descartar"
      />
    </>
  );
}
