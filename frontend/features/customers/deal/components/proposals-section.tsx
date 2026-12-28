"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateField } from "@/components/shared/date-field";
import { failureText, isStale, maybeDone, sendAgain } from "@/components/shared/failure-text";
import { focusNext, useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure } from "@/components/shared/form-sheet";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { maybeRegistered } from "@/components/shared/messages";
import { formatMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { formatDay, localDateTime, toInstant } from "@/features/customers/shared/components/dates";
import { isRental } from "@/features/customers/shared/components/history-text";
import { proposalState, proposalTitle } from "@/features/customers/shared/components/proposal-text";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { useProposals, useTimelineWrites } from "../api/use-timeline";
import { proposalSchema, type ProposalMode } from "../schemas/proposal";
import { useFailureReport } from "./failure-report";

type Proposal = NonNullable<ReturnType<typeof useProposals>["data"]>["rows"][number];
type Status = Proposal["proposal"]["status"];
type Step = { mode: "new" } | { mode: "answer" | "edit"; proposal: Proposal };
type Side = Proposal["proposal"]["made_by"];
type Answer = "accepted" | "refused" | "withdrawn" | "countered";
type Draft = {
  made_by: Side;
  // Undefined out of an answer.
  answer?: Answer;
  amount_cents: number | null;
  text: string | null;
  valid_until: string | null;
};

const shownFirst: Status[] = ["accepted", "open", "expired"];
const changedElsewhere = "Esta proposta mudou em outro lugar. A página já mostra a versão atual.";
const titles: Record<ProposalMode, string> = {
  new: "Registrar proposta",
  answer: "Registrar resposta",
  edit: "Editar proposta",
};
const said: Record<ProposalMode, string> = {
  new: "Proposta registrada.",
  answer: "Resposta registrada.",
  edit: "Proposta salva.",
};
const sideOptions = (buyer: string): { value: Side; label: string }[] => [
  { value: "buyer", label: buyer },
  { value: "owner", label: "Proprietário" },
];
const answerOptions: { value: Answer; label: string }[] = [
  { value: "accepted", label: "Foi aceita" },
  { value: "refused", label: "Foi recusada" },
  { value: "withdrawn", label: "Quem fez desistiu" },
  { value: "countered", label: "Teve contraproposta" },
];

const isWaiting = ({ proposal: { status } }: Proposal) => status === "open" || status === "expired";
const now = () => {
  const { date, time } = localDateTime();
  return toInstant(date, time);
};

export function ProposalsSection({ deal, ...section }: { id: string; title: string; deal: Deal }) {
  const { closed_on, id: dealId, value_cents, version } = deal;
  const titleOf = ({ proposal, amount_cents }: Proposal) => proposalTitle(proposal, amount_cents, isRental(deal));
  const listId = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const control = useSheet(headingRef);
  const query = useProposals(dealId);
  const { answerProposal, register, remove, update } = useTimelineWrites(dealId);
  const { update: updateDeal } = useDealWrites(dealId);
  const report = useFailureReport(dealId);
  const undoId = useActionId();
  const afterRedraw = useAfterRedraw();
  const [step, setStep] = useState<Step>({ mode: "new" });
  const [reloads, setReloads] = useState(0);
  const [showsOthers, setShowsOthers] = useState(false);
  // One button at a time.
  const [isBusy, setIsBusy] = useState(false);
  const rowId = (id: string) => `${listId}-${id}`;

  function open(next: Step, opener: HTMLElement) {
    setStep(next);
    control.show(opener);
  }

  // What refuses it may already be on the page of somebody else: the block shows it behind the refusal.
  async function readAgainIfRefused(request: Promise<unknown>) {
    try {
      await request;
    } catch (error) {
      if (error instanceof ApiError && [404, 409].includes(error.status)) await query.refetch();
      throw error;
    }
  }

  function save({ made_by, answer, amount_cents, text, valid_until }: Draft, actionId: string) {
    const offer = { kind: "proposal" as const, amount_cents, text };
    if (step.mode === "new") {
      return register({ ...offer, occurred_at: now(), proposal: { made_by, valid_until } }, actionId);
    }
    const { id, occurred_at, version } = step.proposal;
    if (step.mode === "edit") return update(id, { ...offer, occurred_at, version, proposal: { valid_until } });
    if (answer && answer !== "countered") return answerProposal(id, { action_id: actionId, version, status: answer });
    const counter = { made_by, valid_until, answers: { id, version } };
    return register({ ...offer, occurred_at: now(), proposal: counter }, actionId);
  }

  async function reload() {
    if (step.mode === "new") return;
    const { data } = await query.refetch({ throwOnError: true });
    const current = data?.rows.find(({ id }) => id === step.proposal.id);
    if (current && isWaiting(current)) {
      setStep({ ...step, proposal: current });
      setReloads((count) => count + 1);
      return;
    }
    control.sheet.onOpenChange(false);
    toast.error(changedElsewhere);
  }

  // For the buttons without a form.
  async function press({ id }: Proposal, request: () => Promise<unknown>, what: string, done: string) {
    if (isBusy) return;
    const key = `proposal-${id}`;
    setIsBusy(true);
    try {
      await answered(key, readAgainIfRefused(request()));
      toast.success(done);
      // The button that was pressed is gone.
      afterRedraw(() => focusNext(null, document.getElementById(rowId(id)) ?? headingRef.current));
    } catch (error) {
      if (saidDoubt(error, key, what, "confira a proposta antes de repetir")) return;
      if (!(error instanceof Error)) return;
      const isChanged = isStale(error) || (error instanceof ApiError && error.status === 404);
      toast.error(isChanged ? changedElsewhere : failureText(error));
    } finally {
      setIsBusy(false);
    }
  }

  async function adoptAmount({ id, amount_cents }: Proposal) {
    if (isBusy) return;
    setIsBusy(true);
    try {
      await updateDeal(version, { value_cents: amount_cents });
      toast.success("Valor do negócio atualizado.");
      afterRedraw(() => focusNext(null, document.getElementById(rowId(id)) ?? headingRef.current));
    } catch (error) {
      await report(error, { what: "o valor do negócio mudou" });
    } finally {
      setIsBusy(false);
    }
  }

  const row = (proposal: Proposal) => {
    const { amount_cents, author, can_edit, id, occurred_at, text, version } = proposal;
    const { status } = proposal.proposal;
    const label = <span className="sr-only">: {titleOf(proposal)}</span>;
    const button = "h-11 aria-disabled:opacity-50 md:h-9";
    const hasCounterOffer = query.data?.rows.some((other) => other.proposal.answers_id === id);
    const offersAmount = status === "accepted" && !closed_on && amount_cents !== (value_cents ?? null);
    return (
      <li key={id} id={rowId(id)} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
        <p className="font-semibold wrap-anywhere">{titleOf(proposal)}</p>
        <p>{proposalState(proposal.proposal)}</p>
        <p className="text-muted-foreground wrap-anywhere">
          {author && `${author} · `}
          <time dateTime={occurred_at} className="tabular-nums">
            {formatDay(localDateTime(occurred_at).date)}
          </time>
        </p>
        {text && <p className="whitespace-pre-wrap wrap-anywhere">{text}</p>}
        {offersAmount && (
          <p className="text-muted-foreground">O valor do negócio continua o mesmo: nada muda sozinho.</p>
        )}
        {hasCounterOffer && (
          <p className="text-muted-foreground">Para desfazer a resposta, remova a contraproposta antes.</p>
        )}
        <div className="flex flex-wrap gap-2 pt-1">
          {offersAmount && (
            <Button
              variant="outline"
              type="button"
              className={button}
              aria-disabled={isBusy}
              onClick={() => void adoptAmount(proposal)}
            >
              Usar este valor no negócio{label}
            </Button>
          )}
          {isWaiting(proposal) && (
            <Button
              variant="outline"
              type="button"
              className={button}
              onClick={(event) => open({ mode: "answer", proposal }, event.currentTarget)}
            >
              Registrar resposta{label}
            </Button>
          )}
          {!isWaiting(proposal) && !hasCounterOffer && (
            <ConfirmDialog
              trigger={
                <Button variant="outline" type="button" className={button} aria-disabled={isBusy}>
                  Desfazer resposta{label}
                </Button>
              }
              title="Desfazer esta resposta?"
              description="A proposta volta a ficar aberta. O histórico guarda o que foi feito."
              confirmLabel="Desfazer resposta"
              destructive={false}
              onConfirm={() => {
                const body = { action_id: undoId({ id, version }), version, status: "open" as const };
                const undo = () => answerProposal(id, body);
                void press(proposal, undo, "a resposta foi desfeita", "A proposta voltou a ficar aberta.");
              }}
              headingRef={headingRef}
            />
          )}
          {can_edit && isWaiting(proposal) && (
            <>
              <Button
                variant="outline"
                type="button"
                className={button}
                onClick={(event) => open({ mode: "edit", proposal }, event.currentTarget)}
              >
                Editar{label}
              </Button>
              <ConfirmDialog
                trigger={
                  <Button variant="outline" type="button" className={button} aria-disabled={isBusy}>
                    Remover{label}
                  </Button>
                }
                title="Remover esta proposta?"
                description="Ela sai da linha do tempo. Não dá para desfazer."
                confirmLabel="Remover"
                onConfirm={() => void press(proposal, () => remove(id), "a proposta foi removida", "Proposta removida.")}
                headingRef={headingRef}
              />
            </>
          )}
        </div>
      </li>
    );
  };

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        <Button
          variant="outline"
          type="button"
          className="h-11 md:h-9"
          onClick={(event) => open({ mode: "new" }, event.currentTarget)}
        >
          Registrar proposta
        </Button>
      }
    >
      <RecordBlock query={query} headingRef={headingRef} what="as propostas">
        {({ rows, hasMore }) => {
          const first = shownFirst.flatMap((status) => rows.filter(({ proposal }) => proposal.status === status));
          const others = rows.filter(({ proposal }) => !shownFirst.includes(proposal.status));
          return (
            <>
              {rows.length === 0 && <p className="text-sm text-muted-foreground">Nenhuma proposta registrada.</p>}
              {first.length > 0 && <ul className="divide-y">{first.map(row)}</ul>}
              {others.length > 0 && (
                <Button
                  variant="outline"
                  type="button"
                  className="h-11 w-fit md:h-9"
                  aria-expanded={showsOthers}
                  onClick={() => setShowsOthers(!showsOthers)}
                >
                  {showsOthers ? "Esconder as outras" : `Ver as outras (${others.length})`}
                </Button>
              )}
              {showsOthers && others.length > 0 && <ul className="divide-y">{others.map(row)}</ul>}
              {hasMore && (
                <p className="text-sm text-muted-foreground">
                  Só as propostas mais novas aparecem aqui. As outras estão no histórico.
                </p>
              )}
            </>
          );
        }}
      </RecordBlock>
      <FormSheet
        title={titles[step.mode]}
        description={step.mode === "answer" ? titleOf(step.proposal) : undefined}
        startsAtTitle={step.mode === "edit"}
        returnsToChoice={step.mode !== "edit"}
        {...control.sheet}
      >
        <ProposalForm
          key={reloads}
          step={step}
          sides={sideOptions(isRental(deal) ? "Inquilino" : "Comprador")}
          onSave={(draft, actionId) => readAgainIfRefused(save(draft, actionId))}
          onSaved={() => control.sheet.onOpenChange(false)}
          onReload={reload}
        />
      </FormSheet>
    </RecordSection>
  );
}

function ProposalForm({
  step,
  sides,
  onSave,
  onSaved,
  onReload,
}: {
  step: Step;
  sides: { value: Side; label: string }[];
  onSave: (draft: Draft, actionId: string) => Promise<unknown>;
  onSaved: () => void;
  onReload: () => Promise<unknown>;
}) {
  const { mode } = step;
  const saved = step.mode === "new" ? undefined : step.proposal;
  const edited = mode === "edit" ? saved : undefined;
  const [failure, setFailure] = useState<Error>();
  const saidLate = useLateFailure(edited ? undefined : maybeRegistered, { recordId: saved?.id });
  const actionId = useActionId();
  const form = useForm({
    resolver: zodResolver(proposalSchema(mode, localDateTime(edited?.occurred_at).date)),
    defaultValues: {
      status: "",
      made_by: "",
      amount: typeof edited?.amount_cents === "number" ? formatMoney(edited.amount_cents) : "",
      text: edited?.text ?? "",
      valid_until: edited?.proposal.valid_until ?? "",
    },
  });
  const { control, formState, register } = form;
  const { errors, isDirty, isSubmitting } = formState;
  const status = useWatch({ control, name: "status" });
  const hasOffer = mode !== "answer" || status === "countered";

  const submit = form.handleSubmit(async ({ amount, text, valid_until, ...chosen }) => {
    setFailure(undefined);
    const typed = sides.find(({ value }) => value === chosen.made_by)?.value;
    const otherSide = saved?.proposal.made_by === "buyer" ? "owner" : "buyer";
    const answer = answerOptions.find(({ value }) => value === chosen.status)?.value;
    const draft: Draft = {
      made_by: mode === "new" && typed ? typed : otherSide,
      answer,
      amount_cents: hasOffer ? (parseMoney(amount) ?? null) : null,
      text: (hasOffer && text) || null,
      valid_until: (hasOffer && valid_until) || null,
    };
    try {
      await onSave(draft, actionId(draft));
    } catch (error) {
      const isShown = saidLate(error) || showFieldFailure(form, error, { amount_cents: "amount" });
      if (!isShown && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success(said[mode]);
    onSaved();
  });

  return (
    <form noValidate className="space-y-6" onSubmit={submit}>
      {failure && (
        <SaveFailure
          error={failure}
          unconfirmed={edited ? undefined : maybeDone(failure, "foi salvo", sendAgain("Salvar", "não vai repetir"))}
          onReload={onReload}
        />
      )}
      {mode === "new" && (
        <Controller
          control={control}
          name="made_by"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="Quem fez a proposta?"
              options={sides}
              onValueChange={onChange}
              error={errors.made_by?.message}
              className="gap-0"
            />
          )}
        />
      )}
      {mode === "answer" && (
        <Controller
          control={control}
          name="status"
          render={({ field: { onChange, ...field } }) => (
            <RadioField
              {...field}
              legend="O que aconteceu?"
              options={answerOptions}
              onValueChange={onChange}
              error={errors.status?.message}
              className="gap-0"
            />
          )}
        />
      )}
      {hasOffer && (
        <>
          <FormField label="Valor da proposta em reais" error={errors.amount?.message}>
            {(field) => <MoneyField {...field} {...register("amount")} />}
          </FormField>
          <FormField
            label="Condições (opcional)"
            help="Por exemplo: entrada, financiamento, o que fica no imóvel."
            error={errors.text?.message}
          >
            {(field) => <Textarea {...field} {...register("text")} />}
          </FormField>
          <Controller
            control={control}
            name="valid_until"
            render={({ field }) => (
              <DateField {...field} label="Prazo para resposta (opcional)" error={errors.valid_until?.message} />
            )}
          />
        </>
      )}
      <p className="text-sm text-muted-foreground">
        É só uma anotação sua. O Imobflix não envia nada a ninguém.
      </p>
      <FormSheetFooter dirty={isDirty} pending={isSubmitting} />
    </form>
  );
}
