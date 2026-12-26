"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { cn } from "cn";
import { ChevronDown } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter, useLateFailure, useRereadAfterDoubt, useSheetPlace } from "@/components/shared/form-sheet";
import type { Role } from "@/components/shared/role-labels";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import {
  ruleChanged,
  ruleConflict,
  useAcceptRule,
  useAgencyRule,
  useUpdateHoldDays,
  type AgencyRule,
  type RuleAcceptance,
  type RuleTerms,
} from "../api/use-agency-rule";
import { formatDays } from "./agency-rule-text";
import { RuleConsent, ruleChangedText, useRuleConsent } from "./rule-consent";
import { RuleSheet, useOpener } from "./rule-sheet";

type HeadingRef = React.RefObject<HTMLHeadingElement | null>;

export function AgencyRuleSection({ role, hasTeam }: { role: Role; hasTeam: boolean }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: rule, isError, isFetching, refetch } = useAgencyRule();
  const id = useId();
  const upToDate = rule && upToDateRule(rule, role);
  const [isOpen, setOpen] = useState(false);
  // What was waiting for somebody stays open once it is done: the button that was used is in it.
  if (rule && !upToDate && !isOpen) setOpen(true);
  if (rule && !rule.current && !rule.accepted && role !== "owner" && role !== "admin") return null;
  return (
    <section aria-labelledby="regra">
      <Card className="gap-3 p-4">
        <div className="relative flex items-center gap-3">
          <div className="flex min-w-0 flex-1 flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5">
            <h2 id="regra" ref={headingRef} tabIndex={-1} className="text-base font-semibold">
              Regra da imobiliária
            </h2>
            {upToDate && (
              <p id={`${id}-summary`} className="text-sm text-muted-foreground tabular-nums">
                {!isOpen && `Prazo de ${formatDays(upToDate.hold_days)}`}
              </p>
            )}
          </div>
          {upToDate && (
            <button
              type="button"
              aria-expanded={isOpen}
              aria-controls={`${id}-content`}
              aria-labelledby={`regra ${id}-summary`}
              className="-my-2 -mr-3 flex size-11 shrink-0 items-center justify-center outline-none after:absolute after:-inset-2 focus-visible:after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
              onClick={() => setOpen(!isOpen)}
            >
              <ChevronDown className={cn("size-5 text-muted-foreground", isOpen && "rotate-180")} aria-hidden />
            </button>
          )}
        </div>
        {rule ? (
          // Only hidden: a sheet opened from here goes on, and gives the focus back.
          <div id={`${id}-content`} hidden={!isOpen} className="space-y-3">
            <RuleContent rule={rule} role={role} hasTeam={hasTeam} headingRef={headingRef} />
          </div>
        ) : isError ? (
          <ErrorState
            description="Não foi possível carregar a regra."
            retrying={isFetching}
            onRetry={() => {
              void refetch();
              headingRef.current?.focus();
            }}
          />
        ) : (
          <Delayed>
            <div aria-busy="true">
              <span className="sr-only">Carregando a regra…</span>
              <Skeleton className="h-5 w-40" />
            </div>
          </Delayed>
        )}
      </Card>
    </section>
  );
}

function changeOf({ current, accepted }: AgencyRule) {
  if (!current) return null;
  if (!accepted) return { text: "Você ainda não aceitou a regra desta imobiliária." };
  const before = <strong>{formatDays(accepted.hold_days)}</strong>;
  const now = <strong>{formatDays(current.hold_days)}</strong>;
  const sameDeadline = accepted.hold_days === current.hold_days;
  if (accepted.text_version !== current.text_version) {
    return sameDeadline
      ? {
          text: `O texto da regra mudou. O prazo continua de ${formatDays(current.hold_days)}.`,
          until: "Enquanto você não aceitar o novo texto, vale o que você aceitou.",
        }
      : {
          text: (
            <>
              O texto da regra mudou. Você aceitou {before}, e o prazo atual é de {now}.
            </>
          ),
          until: "Enquanto você não aceitar a nova regra, vale o que você aceitou.",
        };
  }
  if (sameDeadline) return null;
  return {
    text: (
      <>
        Você aceitou {before}. O prazo atual é de {now}.
      </>
    ),
    until: "Enquanto você não aceitar o novo, vale o que você aceitou.",
  };
}

// The rule that holds for this person, when nobody has anything to do about it.
function upToDateRule(rule: AgencyRule, role: Role) {
  if (role === "owner") return rule.current;
  if (role === "admin" && !rule.current) return null;
  return changeOf(rule) ? null : rule.accepted;
}

const actionClass = "h-11 w-full md:h-9 md:w-auto";

function RuleContent({
  rule,
  role,
  hasTeam,
  headingRef,
}: {
  rule: AgencyRule;
  role: Role;
  hasTeam: boolean;
  headingRef: HeadingRef;
}) {
  const [reading, setReading] = useState(false);
  const [accepting, setAccepting] = useState(false);
  const { remember, onCloseAutoFocus } = useOpener(headingRef);
  const isOwner = role === "owner";
  const { current, accepted } = rule;
  const change = isOwner ? null : changeOf(rule);
  const shown = isOwner ? current : accepted;

  return (
    <>
      <div className="space-y-2 text-sm">
        {isOwner && current && (
          <>
            <p>Quem entra na imobiliária aceita esta regra. Ela diz com quem ficam os clientes se a pessoa sair.</p>
            <p>
              Prazo dos negócios retidos: <strong>{formatDays(current.hold_days)}</strong>
            </p>
          </>
        )}
        {isOwner && !current && (
          <>
            <p>Prazo dos negócios retidos: não definido</p>
            <p>Enquanto não houver prazo, ninguém consegue aceitar um convite.</p>
          </>
        )}
        {role === "admin" && !current && (
          <p>
            O titular ainda não definiu o prazo dos negócios retidos. Enquanto isso, ninguém consegue aceitar um convite.
          </p>
        )}
        {change && (
          <>
            <p>{change.text}</p>
            {change.until && <p>{change.until}</p>}
          </>
        )}
        {!change && accepted && (
          <p>
            Você aceitou em {formatDateTime(accepted.accepted_at)}, com prazo de {formatDays(accepted.hold_days)} para os
            negócios retidos.
          </p>
        )}
      </div>
      <div className="flex flex-col gap-2 md:flex-row md:items-center md:gap-4">
        {isOwner && <DeadlineSheet current={current} hasTeam={hasTeam} />}
        {change && (
          <Button
            variant="outline"
            className={actionClass}
            onClick={(event) => {
              remember(event);
              setAccepting(true);
            }}
          >
            Ler e aceitar
          </Button>
        )}
        {!change && shown && (
          <Button
            variant="link"
            className={`${actionClass} md:px-0`}
            onClick={(event) => {
              remember(event);
              setReading(true);
            }}
          >
            Ler a regra
          </Button>
        )}
        {!isOwner && accepted && (
          <Button asChild variant="link" className={`${actionClass} md:px-0`}>
            <Link href="/configuracoes/seguranca/regras-aceitas">Regras que aceitei</Link>
          </Button>
        )}
      </div>
      {shown && (
        <RuleSheet
          title="Regra da imobiliária"
          description={`Versão ${shown.text_version} da regra.`}
          version={shown.text_version}
          holdDays={shown.hold_days}
          open={reading}
          onOpenChange={setReading}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      )}
      {!isOwner && current && (
        <FormSheet
          title="Regra da imobiliária"
          startsAtTitle
          open={accepting}
          onOpenChange={setAccepting}
          onCloseAutoFocus={onCloseAutoFocus}
        >
          <AcceptForm current={current} accepted={accepted} onClose={() => setAccepting(false)} />
        </FormSheet>
      )}
    </>
  );
}

function AcceptForm({
  current,
  accepted,
  onClose,
}: {
  current: RuleTerms;
  accepted?: RuleAcceptance | null;
  onClose: () => void;
}) {
  const placeOf = useSheetPlace();
  const saidLate = useLateFailure();
  const { refetch } = useAgencyRule();
  const rereadAfter = useRereadAfterDoubt(refetch);
  const accept = useAcceptRule();
  const consent = useRuleConsent(current);
  // What was in force when the sheet opened: the new acceptance arrives before the sheet has closed.
  const [before] = useState(accepted);
  const [checking, setChecking] = useState(false);
  const busy = accept.isPending || accept.isSuccess || checking;
  const changed = consent.changed || ruleChanged(accept.error) || ruleConflict(accept.error);

  const save = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const answer = consent.answer();
    if (!answer) return;
    try {
      await accept.mutateAsync(answer);
    } catch (failure) {
      rereadAfter(failure);
      setChecking(true);
      const reread = ruleChanged(failure) || ruleConflict(failure) ? (await refetch()).data : undefined;
      // Two answers at once: the other one may have accepted this same rule.
      if (!ruleConflict(failure) || !reread?.accepted || changeOf(reread)) {
        if (ruleChanged(failure) || ruleConflict(failure)) consent.untick();
        setChecking(false);
        saidLate(failure);
        return;
      }
    }
    toast.success(`Você aceitou a nova regra, com prazo de ${formatDays(answer.hold_days)}.`);
    if (placeOf() !== "closed") onClose();
  };

  return (
    <form noValidate method="post" onSubmit={(event) => void save(event)} className="space-y-6">
      {!checking && changed && (
        <div key={accept.submittedAt} ref={focusOnMount} data-slot="save-failure" tabIndex={-1}>
          <FormAlert>{ruleChangedText}</FormAlert>
        </div>
      )}
      {!checking && !changed && accept.error && <SaveFailure key={accept.submittedAt} error={accept.error} />}
      <div className="space-y-2 text-sm">
        <dl className="space-y-2">
          {before && (
            <div>
              <dt className="text-muted-foreground">Você aceitou</dt>
              <dd className="font-semibold">
                {formatDays(before.hold_days)}, em {formatDateTime(before.accepted_at)}
              </dd>
            </div>
          )}
          <div>
            <dt className="text-muted-foreground">Regra atual</dt>
            <dd className="font-semibold">{formatDays(current.hold_days)}</dd>
          </div>
        </dl>
        {before && <p>Enquanto você não aceitar, vale o que você aceitou.</p>}
      </div>
      <RuleConsent
        terms={current}
        heading="h3"
        missingText="Marque a caixa para aceitar a regra."
        box={consent.box}
      />
      {consent.readable && (
        <FormSheetFooter dirty={false} pending={busy} pendingLabel="Aceitando…" cancelLabel="Agora não">
          Aceitar regra
        </FormSheetFooter>
      )}
    </form>
  );
}

const deadlineError = "Informe um número inteiro de 1 a 180.";
const deadlineSchema = z.object({
  hold_days: z
    .string()
    .trim()
    .regex(/^\d{1,3}$/, deadlineError)
    .transform(Number)
    .refine((days) => days >= 1 && days <= 180, deadlineError),
});

function DeadlineSheet({ current, hasTeam }: { current?: RuleTerms | null; hasTeam: boolean }) {
  const [open, setOpen] = useState(false);
  const title = current ? "Alterar prazo" : "Definir prazo";
  return (
    <FormSheet
      trigger={
        <Button variant={current ? "outline" : "default"} className={actionClass}>
          {title}
        </Button>
      }
      title={title}
      open={open}
      onOpenChange={setOpen}
    >
      <DeadlineForm current={current} hasTeam={hasTeam} onClose={() => setOpen(false)} />
    </FormSheet>
  );
}

function DeadlineForm({
  current,
  hasTeam,
  onClose,
}: {
  current?: RuleTerms | null;
  hasTeam: boolean;
  onClose: () => void;
}) {
  const [before] = useState(current);
  const placeOf = useSheetPlace();
  const saidLate = useLateFailure(undefined, { recordId: "agency-rule" });
  const { refetch } = useAgencyRule();
  const rereadAfter = useRereadAfterDoubt(refetch);
  const update = useUpdateHoldDays();
  const form = useForm({
    resolver: zodResolver(deadlineSchema),
    defaultValues: { hold_days: before ? String(before.hold_days) : "" },
  });
  const { errors, isDirty } = form.formState;
  const busy = update.isPending || update.isSuccess;

  const save = (event: React.FormEvent) => form.handleSubmit(async ({ hold_days }) => {
    if (busy) return;
    try {
      await update.mutateAsync(hold_days);
    } catch (failure) {
      rereadAfter(failure);
      if (!saidLate(failure) && showFieldFailure(form, failure)) update.reset();
      return;
    }
    saidLate.answered();
    toast.success(before ? `Prazo alterado para ${formatDays(hold_days)}.` : `Prazo definido: ${formatDays(hold_days)}.`, {
      description: hasTeam ? "Avise a equipe: cada pessoa vê o novo prazo em Membros." : undefined,
    });
    if (placeOf() !== "closed") onClose();
  })(event);

  return (
    <form noValidate method="post" onSubmit={(event) => void save(event)} className="space-y-6">
      {update.error && (
        <SaveFailure
          key={update.submittedAt}
          error={update.error}
          onReload={async () => {
            await refetch({ throwOnError: true });
            onClose();
          }}
        />
      )}
      <FormField
        label="Prazo dos negócios retidos, em dias"
        help="De 1 a 180 dias corridos, a contar do dia da saída."
        error={errors.hold_days?.message}
      >
        {(control) => <Input {...control} {...form.register("hold_days")} autoComplete="off" inputMode="numeric" />}
      </FormField>
      <p className="text-sm">
        {before
          ? "O novo prazo vale para quem entrar a partir de agora, inclusive com convite já enviado. Quem já participa continua com o prazo que aceitou, a menos que aceite o novo."
          : "Vale para quem entrar a partir de agora, inclusive com convite já enviado."}
      </p>
      <FormSheetFooter dirty={isDirty} pending={busy} />
    </form>
  );
}
