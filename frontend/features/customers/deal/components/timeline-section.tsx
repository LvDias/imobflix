"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryState } from "nuqs";
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone, sendAgain } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { useLateFailure } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { mayBeSaved } from "@/components/shared/text-loss";
import { TermsChanged } from "@/components/shared/terms-watch";
import { useActionId } from "@/components/shared/use-action-id";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
import { ActivitySheet } from "@/features/customers/shared/components/activity-sheet";
import { localDateTime, nearDay, toInstant } from "@/features/customers/shared/components/dates";
import { useOfferFollowUp } from "@/features/customers/shared/components/follow-ups";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { parseAsOption } from "@/features/customers/shared/components/option-parser";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { Timeline } from "@/features/customers/shared/components/timeline";
import { recordKindLabels } from "@/features/customers/shared/schemas/activity";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Deal } from "../api/use-deal";
import { useLatestContacts, useTimeline, useTimelineWrites } from "../api/use-timeline";
import { commentSchema } from "../schemas/deal";

const typeLabels = { record: "Comentários e contatos", history: "Mudanças" };
const options = [{ value: "", label: "Tudo" }, ...Object.entries(typeLabels).map(([value, label]) => ({ value, label }))];
const typeParser = parseAsOption(typeLabels);

export function TimelineSection({ deal: { funnel, id: dealId }, ...section }: { id: string; title: string; deal: Deal }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const openerRef = useRef<HTMLButtonElement>(null);
  const offerFollowUp = useOfferFollowUp(openerRef);
  const [type, setType] = useQueryState("historico", typeParser);
  const [registering, setRegistering] = useState(false);
  // An address with a filter already asks for the whole history.
  const [showsAll, setShowsAll] = useState(type !== null);
  const latest = useLatestContacts(dealId);
  const query = useTimeline(dealId, type ?? undefined);
  const { register, update, remove } = useTimelineWrites(dealId);
  const entries = query.data?.rows;
  const wide = useMediaQuery("(min-width: 768px)");
  const show = (value: string) => void setType(value === "record" || value === "history" ? value : null);
  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        <ActivitySheet
          trigger={
            <Button ref={openerRef} variant="outline" className="h-11 md:h-9">
              Registrar contato
            </Button>
          }
          open={registering}
          onOpenChange={setRegistering}
          onSave={register}
          onSaved={offerFollowUp}
        />
      }
    >
      <CommentForm onSave={register} />
      <Button
        variant="outline"
        className="h-11 w-fit md:h-9"
        onClick={() => {
          if (showsAll) void setType(null);
          setShowsAll(!showsAll);
        }}
      >
        {showsAll ? "Ver só os últimos" : "Ver tudo"}
      </Button>
      {!showsAll && <LatestContacts query={latest} headingRef={headingRef} />}
      {showsAll && (wide ? (
        <RadioField
          legend="Mostrar"
          options={options}
          value={type ?? ""}
          onValueChange={show}
          className="flex flex-wrap gap-x-6 gap-y-0"
        />
      ) : (
        <FormField label="Mostrar">
          {(control) => (
            <NativeSelect {...control} value={type ?? ""} onChange={(event) => show(event.target.value)}>
              {options.map(({ value, label }) => (
                <NativeSelectOption key={value} value={value}>
                  {label}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      ))}
      {showsAll && query.isRefetchError && !query.isFetchNextPageError && (
        <LoadFailure retrying={query.isFetching} onRetry={() => void query.refetch()}>
          Não foi possível atualizar.
        </LoadFailure>
      )}
      {!showsAll ? null : type && entries?.length === 0 ? (
        <div className="space-y-3">
          <p className="text-sm text-muted-foreground">Nada encontrado com estes filtros.</p>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              headingRef.current?.focus();
              void setType(null);
            }}
          >
            Limpar filtros
          </Button>
        </div>
      ) : (
        <Timeline
          place="deal"
          funnel={funnel}
          entries={entries}
          query={query}
          headingRef={headingRef}
          onSave={update}
          onRemove={remove}
        />
      )}
    </RecordSection>
  );
}

// Only what was done and when: what was written is in the whole history.
function LatestContacts({
  query,
  headingRef,
}: {
  query: ReturnType<typeof useLatestContacts>;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  return (
    <RecordBlock query={query} headingRef={headingRef} what="os últimos contatos">
      {({ rows }) =>
        rows.length === 0 ? (
          <p className="text-sm text-muted-foreground">Nenhum contato registrado ainda.</p>
        ) : (
          <ul className="divide-y">
            {rows.map(
              (entry) =>
                entry.type === "record" && (
                  <li key={entry.id} className="flex flex-wrap justify-between gap-x-3 py-2 text-sm">
                    <span>{entry.kind === "note" ? "Comentário" : recordKindLabels[entry.kind]}</span>
                    <time dateTime={entry.occurred_at} className="text-muted-foreground tabular-nums">
                      {nearDay(localDateTime(entry.occurred_at).date)}
                    </time>
                  </li>
                ),
            )}
          </ul>
        )
      }
    </RecordBlock>
  );
}

function CommentForm({ onSave }: { onSave: ReturnType<typeof useTimelineWrites>["register"] }) {
  const [failure, setFailure] = useState<Error>();
  const formRef = useRef<HTMLFormElement>(null);
  const saidLate = useLateFailure(mayBeSaved("Comentário"), { name: "Comentário", formRef });
  const [saved, setSaved] = useState(0);
  const actionId = useActionId();
  const form = useForm({ resolver: zodResolver(commentSchema), defaultValues: { text: "" } });
  const { errors, isDirty, isSubmitting } = form.formState;

  const submit = form.handleSubmit(async ({ text }, event) => {
    setFailure(undefined);
    const { date, time } = localDateTime();
    try {
      // The time is of each try, so it stays out of the code. The form goes on after saving: the next one is another comment.
      await onSave(
        { kind: "note", occurred_at: toInstant(date, time), amount_cents: null, text },
        actionId({ text, saved }),
      );
    } catch (error) {
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    // The form goes on, and what comes next is another comment.
    saidLate.answered();
    if (event?.target instanceof Element) event.target.removeAttribute("data-unconfirmed");
    setSaved((count) => count + 1);
    toast.success("Comentário salvo.");
    form.setFocus("text");
    form.reset();
  });

  return (
    <form
      ref={formRef}
      noValidate
      data-sending={isSubmitting || undefined}
      className="space-y-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void submit(event);
      }}
    >
      {failure && <SaveFailure error={failure} unconfirmed={maybeDone(failure, "foi salvo", sendAgain("Comentar", "não vai repetir"))} />}
      <FormField label="Escreva um comentário" error={errors.text?.message}>
        {(control) => <Textarea {...control} {...form.register("text")} readOnly={isSubmitting} />}
      </FormField>
      <TermsChanged dirty={isDirty} />
      <Button type="submit" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isSubmitting}>
        {isSubmitting ? "Comentando…" : "Comentar"}
      </Button>
    </form>
  );
}
