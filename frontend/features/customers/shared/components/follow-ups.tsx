"use client";

import { MapPin, Plus } from "lucide-react";
import Link from "next/link";
import { createContext, use, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { FormSheet, isUnconfirmed } from "@/components/shared/form-sheet";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { giveFocusBack, lastingNotice, saidDoubt, twoButtons } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { maybeRegistered } from "@/components/shared/messages";
import { shownElement } from "@/components/shared/shown-element";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import type { SearchContacts } from "./contact-search";
import type { DealRef } from "./deal-link";
import { dueText, type DueDate } from "./dates";
import { CompletionForm, type FollowUpResult } from "./completion-form";
import { HandOverForm } from "./hand-over-form";
import { FollowUpForm, type FollowUpStart, type FollowUpValues } from "./follow-up-form";
import { goneText, isGone } from "./is-gone";
import type { PropertySlots } from "./property-slots";

export type FollowUp = DueDate & {
  id: string;
  action: string;
  contact: components["schemas"]["FollowUpContactDto"];
  deal?: DealRef | null;
  assignee?: { id: string; name: string } | null;
  // Only of a visit, also with visits turned off.
  visit?: components["schemas"]["VisitDto"] | null;
};

export type FollowUpSource = {
  searchContacts: SearchContacts;
  openDeals: (contactId: string, signal: AbortSignal) => Promise<DealRef[]>;
  // `actionId` repeats when the same form sends the same content again: the API then answers the first follow-up.
  create: (values: FollowUpValues, actionId: string) => Promise<unknown>;
  // `seen`: as it was when the sheet opened, never as the list reads it again behind.
  update: (id: string, values: FollowUpValues, seen: FollowUpValues) => Promise<unknown>;
  complete: (id: string, result: (FollowUpResult & { seen?: FollowUpValues }) | null) => Promise<unknown>;
  remove: (followUp: FollowUp) => Promise<unknown>;
  reload: () => Promise<unknown>;
};

type Step =
  | { kind: "create"; start?: FollowUpStart }
  // `onRemove`: only "Editar" offers it.
  | { kind: "edit" | "complete" | "handOver"; followUp: FollowUp; onRemove?: () => void; cancels?: boolean };

const titles = {
  create: "Novo follow-up",
  edit: "Editar follow-up",
  complete: "Concluir follow-up",
  handOver: "Passar follow-up",
};
const visitTitles = { ...titles, create: "Marcar visita", edit: "Editar visita", complete: "Como foi a visita?" };

const FollowUpContext = createContext<{
  open: (step: Step, returnFocus: () => void) => void;
  remove: (followUp: FollowUp) => Promise<void>;
} | null>(null);

export function useFollowUps() {
  const value = use(FollowUpContext);
  if (!value) throw new Error("useFollowUps needs a FollowUpProvider above it");
  return value;
}

export function FollowUpProvider({
  source,
  fixed,
  visitAt,
  PropertySearch,
  children,
}: {
  source: FollowUpSource;
  fixed?: Pick<FollowUpStart, "contact" | "deal">;
  // Where a visit scheduled from this page would be.
  visitAt?: Pick<FollowUpStart, "action" | "visit">;
  PropertySearch?: PropertySlots["Search"];
  children: React.ReactNode;
}) {
  const [step, setStep] = useState<Step>({ kind: "create" });
  const [open, setOpen] = useState(false);
  const shown = useRef<Step>(null);
  const returnFocus = useRef(() => {});

  function show(next: Step) {
    shown.current = next;
    setStep(next);
    setOpen(true);
  }

  function showNext({ action, contact, deal, assignee, visit }: FollowUp) {
    show({ kind: "create", start: { action: visit ? undefined : action, contact, deal, assignee } });
  }

  function close() {
    shown.current = null;
    setOpen(false);
  }

  const readAgain = () => source.reload().catch(() => {});

  async function reportGone(error: unknown) {
    toast.error(goneText(error));
    await readAgain();
  }

  // A new follow-up, equal to the one removed: with the same code, trying again never makes two.
  async function restore(followUp: FollowUp & { assignee: { id: string } }, actionId: string) {
    giveFocusBack();
    const values = valuesOf(followUp);
    try {
      await source.create(values, actionId);
      toast.success("O follow-up voltou para a lista.");
    } catch (error) {
      if (!(error instanceof Error)) return;
      const again = { label: "Tentar de novo", onClick: () => void restore(followUp, actionId) };
      if (isUnconfirmed(error)) {
        const text = maybeDone(error, "o follow-up voltou", "toque em Tentar de novo: ele não vai repetir");
        toast.error(text, { ...lastingNotice, action: again, cancel: lastingNotice.action, classNames: twoButtons });
      } else toast.error(`O follow-up não voltou. ${failureText(error)}`, lastingNotice);
    }
  }

  async function remove(followUp: FollowUp) {
    const { id, assignee } = followUp;
    const key = `remove-${id}`;
    try {
      await answered(key, readAgainIfUnsure(source, source.remove(followUp)));
      // The API takes no new follow-up without a person in charge.
      const undo = assignee && {
        duration: 10_000,
        action: { label: "Desfazer", onClick: () => void restore({ ...followUp, assignee }, crypto.randomUUID()) },
        classNames: lastingNotice.classNames,
      };
      toast.success("Follow-up removido.", undo || undefined);
    } catch (error) {
      const what = `o follow-up “${followUp.action}” foi removido`;
      if (saidDoubt(error, key, what, "confira os follow-ups do cliente antes de repetir", { hasName: true })) return;
      if (!isGone(error)) throw error;
      await reportGone(error);
    }
  }

  function finish(from: Step, then: () => void) {
    if (shown.current === from) then();
  }

  const visit = step.kind === "create" ? step.start?.visit : step.followUp.visit;

  return (
    <FollowUpContext
      value={{
        open: (next, onReturn) => {
          returnFocus.current = onReturn;
          show(next);
        },
        remove,
      }}
    >
      {children}
      <FormSheet
        title={(visit ? visitTitles : titles)[step.kind]}
        description={step.kind === "complete" || step.kind === "handOver" ? step.followUp.action : undefined}
        open={open}
        startsAtTitle={step.kind === "edit"}
        onOpenChange={(next) => {
          if (!next) close();
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          returnFocus.current();
        }}
      >
        {step.kind === "handOver" && (
          <HandOverForm
            followUp={step.followUp}
            onSave={(values) => source.update(step.followUp.id, values, valuesOf(step.followUp))}
            onKept={readAgain}
            onSaved={(name) => {
              toast.success(`Follow-up passado para ${name}.`);
              finish(step, close);
            }}
            onGone={async (error) => {
              await reportGone(error);
              finish(step, close);
            }}
          />
        )}
        {step.kind === "complete" && (
          <CompletionForm
            visitOn={visit ? step.followUp.due_on : undefined}
            cancels={step.cancels}
            onComplete={(result) => {
              const seen = visit && result ? { ...result, seen: valuesOf(step.followUp) } : result;
              return readAgainIfUnsure(source, source.complete(step.followUp.id, seen));
            }}
            onCompleted={(another) => {
              const { deal } = step.followUp;
              // Not over the next follow-up, nor in the page of that deal.
              const said = visit ? "Resultado da visita salvo." : "Follow-up concluído.";
              toast.success(said, deal && !another && !fixed?.deal ? toDeal(deal.id) : undefined);
              finish(step, () => {
                if (another) showNext(step.followUp);
                else close();
              });
            }}
            onKept={readAgain}
            onGone={async (error, opensNext) => {
              await reportGone(error);
              const isDone = error instanceof ApiError && error.status === 409;
              finish(step, () => (opensNext && isDone ? showNext(step.followUp) : close()));
            }}
          />
        )}
        {step.kind === "create" && (
          <NewFollowUpForm
            source={source}
            fixed={fixed}
            start={{ ...step.start, ...(visit && visitAt), ...fixed }}
            PropertySearch={PropertySearch}
            onSaved={(said) => {
              toast.success(said);
              finish(step, close);
            }}
          />
        )}
        {step.kind === "edit" && (
          <FollowUpForm
            source={source}
            fixed={fixed}
            start={step.followUp}
            PropertySearch={PropertySearch}
            recordId={step.followUp.id}
            keepsNobody={!step.followUp.assignee}
            startsInText={false}
            onSave={(values) => source.update(step.followUp.id, values, valuesOf(step.followUp))}
            onKept={readAgain}
            onSaved={(said) => {
              toast.success(said);
              finish(step, close);
            }}
            onGone={async (error) => {
              await reportGone(error);
              finish(step, close);
            }}
            end={
              visit ? (
                <Button
                  variant="outline"
                  type="button"
                  className="h-11 w-full md:h-9 md:w-auto"
                  onClick={() => show({ kind: "complete", followUp: step.followUp, cancels: true })}
                >
                  Cancelar visita
                </Button>
              ) : (
                step.onRemove && (
                  <RemoveButton followUp={step.followUp} onRemove={step.onRemove} onClosed={() => finish(step, close)} />
                )
              )
            }
          />
        )}
      </FormSheet>
    </FollowUpContext>
  );
}

function RemoveButton({
  followUp: { action, assignee, ...due },
  onRemove,
  onClosed,
}: {
  followUp: FollowUp;
  onRemove: () => void;
  onClosed: () => void;
}) {
  const { closed, onClosed: questionClosed } = useWhenClosed();
  return (
    <ConfirmDialog
      trigger={
        <Button variant="outline" type="button" className="h-11 w-full md:h-9 md:w-auto">
          Remover follow-up
        </Button>
      }
      title="Remover este follow-up?"
      description={`“${action}”. Data: ${dueText(due)}. ${
        assignee ? "Depois de remover, você tem alguns segundos para desfazer." : "Não dá para desfazer."
      }`}
      confirmLabel="Remover"
      onConfirm={() => {
        onRemove();
        // The sheet gives the focus back to the list, and the question would take it from there.
        void closed().then(onClosed);
      }}
      onClosed={questionClosed}
      headingRef={useRef<HTMLElement>(null)}
    />
  );
}

const valuesOf = ({ action, due_on, due_time, assignee, contact, deal, visit }: FollowUp): FollowUpValues => ({
  action,
  due_on,
  due_time: due_time?.slice(0, 5) ?? null,
  assignee_id: assignee?.id ?? null,
  contact_id: contact.id,
  deal_id: deal?.id ?? null,
  ...(visit && { visit: { property_id: visit.property_id ?? null, note: visit.note ?? null } }),
});

const toDeal = (id: string) => {
  const notice = `follow-up-of-${id}`;
  return {
    id: notice,
    duration: 10_000,
    action: (
      <Link data-button href={`/negocios/${id}`} onClick={() => toast.dismiss(notice)}>
        Abrir negócio
      </Link>
    ),
  };
};

// The notice asks to check the list, which has to show what was saved.
async function readAgainIfUnsure(source: FollowUpSource, request: Promise<unknown>) {
  try {
    await request;
  } catch (error) {
    if (error instanceof Error && isUnconfirmed(error)) void source.reload().catch(() => {});
    throw error;
  }
}

function NewFollowUpForm({
  source,
  ...props
}: Pick<React.ComponentProps<typeof FollowUpForm>, "fixed" | "start" | "onSaved" | "PropertySearch"> & { source: FollowUpSource }) {
  const actionId = useActionId();
  const create = (values: FollowUpValues) => readAgainIfUnsure(source, source.create(values, actionId(values)));
  return <FollowUpForm {...props} source={source} unconfirmed={maybeRegistered} onSave={create} />;
}

// The notice of a conversation leads to the next follow-up, about the customer or the deal of the page. It leaves with the page.
export function useOfferFollowUp(openerRef: React.RefObject<HTMLElement | null>) {
  const { open } = useFollowUps();
  const isShown = useRef(false);
  const notice = useRef<string | number>(undefined);
  useLayoutEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
      if (notice.current !== undefined) toast.dismiss(notice.current);
    };
  }, []);
  return (said: string) => {
    if (!isShown.current) return void toast.success(said);
    notice.current = toast.success(said, {
      duration: 10_000,
      classNames: lastingNotice.classNames,
      action: {
        label: "Marcar follow-up",
        onClick: (event) => {
          // It may have something typed, and this one would take its place.
          if (shownElement("[role=dialog][data-state=open]")) {
            event.preventDefault();
            toast.info("Salve ou feche o que está aberto antes de marcar o follow-up.");
            return;
          }
          giveFocusBack();
          open({ kind: "create" }, () => openerRef.current?.focus());
        },
      },
    });
  };
}

const newVisit: Step = { kind: "create", start: { visit: {} } };

export function NewVisitButton(props: Pick<React.ComponentProps<typeof NewFollowUpButton>, "headingRef" | "variant">) {
  const { data: user } = useCurrentUser();
  return user?.visits_enabled ? <NewFollowUpButton {...props} visit /> : null;
}

export function NewFollowUpButton({
  headingRef,
  visit = false,
  ...props
}: Omit<React.ComponentProps<typeof Button>, "children" | "onClick"> & {
  // Takes the focus when the first follow-up takes this button away.
  headingRef?: React.RefObject<HTMLElement | null>;
  visit?: boolean;
}) {
  const { open } = useFollowUps();
  return (
    <Button
      type="button"
      className="h-11 md:h-9"
      {...props}
      onClick={(event) => {
        const button = event.currentTarget;
        open(visit ? newVisit : { kind: "create" }, () => (button.isConnected ? button : headingRef?.current)?.focus());
      }}
    >
      {visit ? <MapPin aria-hidden /> : <Plus aria-hidden />}
      {visit ? "Marcar visita" : "Novo follow-up"}
    </Button>
  );
}
