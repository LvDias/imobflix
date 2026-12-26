"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { focusNext, useKeptFocus } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { useLateFailure, useRereadAfterDoubt } from "@/components/shared/form-sheet";
import { LeaveDialog, useLeaveGuard } from "@/components/shared/leave-dialog";
import { useRowNote, useRows } from "@/components/shared/record-rows";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { TermsChanged } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { changedHelp, changedText, SavedText, type ChangedText } from "@/features/customers/shared/components/changed-text";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useDealWrites, type Deal } from "../api/use-deal";
import { descriptionSchema } from "../schemas/deal";
import { EditButton } from "./edit-button";

// Set while something typed is not saved: asks about it, and goes on only when it is discarded.
export type AskFirst = React.RefObject<((next: () => void) => void) | null>;

export function DescriptionSection({
  deal,
  askFirst,
  formRef,
  ...section
}: {
  id: string;
  title: string;
  deal: Deal;
  askFirst: AskFirst;
  // Of this page, for who has to find the field also in a closed row.
  formRef: React.RefObject<HTMLFormElement | null>;
}) {
  // The two buttons that open the form take the place of each other when the text arrives.
  const { buttonRef: editRef, shown } = useKeptFocus();
  const [start, setStart] = useState<Deal>();
  const returning = useRef(false);
  const editing = start !== undefined;
  const { reload } = useDealWrites(deal.id);

  useEffect(() => {
    if (editing) returning.current = true;
    else if (returning.current) {
      returning.current = false;
      focusNext(null, shown.current);
    }
  }, [editing, shown]);

  const open = () => setStart(deal);

  return (
    <RecordSection
      {...section}
      // Never the text: it is free and may speak of the customer.
      summary={deal.description ? "Com texto" : "Sem descrição"}
      action={!editing && deal.description && <EditButton ref={editRef} of={section.title} onClick={open} />}
    >
      {start && (
        <DescriptionForm
          deal={start}
          rowId={section.id}
          title={section.title}
          formRef={formRef}
          askFirst={askFirst}
          onClose={() => setStart(undefined)}
          onReload={async () => {
            const current = await reload();
            if (current) setStart(current);
            return current;
          }}
        />
      )}
      {!editing && deal.description && (
        <p className="text-sm whitespace-pre-wrap wrap-anywhere">{deal.description}</p>
      )}
      {!editing && !deal.description && (
        <>
          <p className="text-sm text-muted-foreground">Sem descrição.</p>
          <Button ref={editRef} variant="outline" className="h-11 w-fit md:h-9" onClick={open}>
            Adicionar <span className="sr-only">descrição</span>
          </Button>
        </>
      )}
    </RecordSection>
  );
}

function DescriptionForm({
  deal,
  rowId,
  title,
  formRef,
  askFirst,
  onClose,
  onReload,
}: {
  deal: Deal;
  rowId: string;
  title: string;
  formRef: React.RefObject<HTMLFormElement | null>;
  askFirst: AskFirst;
  onClose: () => void;
  onReload: () => Promise<Deal | undefined>;
}) {
  const rows = useRows();
  const textRef = {
    get current() {
      return formRef.current?.querySelector("textarea") ?? null;
    },
  };
  const cancelRef = useRef<HTMLButtonElement>(null);
  const router = useRouter();
  const [asking, setAsking] = useState(false);
  const [exit, setExit] = useState<string>();
  const [next, setNext] = useState<() => void>();
  const [failure, setFailure] = useState<Error>();
  const [changed, setChanged] = useState<ChangedText>();
  const { update, reload } = useDealWrites(deal.id);
  const saidLate = useLateFailure(undefined, { name: title, formRef, recordId: deal.id });
  const rereadAfter = useRereadAfterDoubt(reload);
  const form = useForm({
    resolver: zodResolver(descriptionSchema),
    defaultValues: { description: deal.description ?? "" },
  });
  const { errors, isDirty, isSubmitting } = form.formState;

  useLeaveGuard(isDirty, setExit);
  useRowNote(isDirty && "Texto não salvo", true);
  // The question is about this field, and "Continuar editando" goes back to it: a hidden one takes no focus.
  const isQuestion = asking || exit !== undefined || next !== undefined;
  const show = useEffectEvent(() => rows?.toggle(rowId, true));
  useLayoutEffect(() => {
    if (isQuestion) show();
  }, [isQuestion]);
  useImperativeHandle<AskFirst["current"], AskFirst["current"]>(
    askFirst,
    () => {
      if (!isDirty) return null;
      return (go) => {
        setNext(() => go);
      };
    },
    [isDirty],
  );

  const submit = form.handleSubmit(async ({ description }) => {
    setFailure(undefined);
    try {
      await update(deal.version, { description: description || null });
    } catch (error) {
      // The failure shows in the form: the row opens first, so the field or the alert can take the focus.
      flushSync(() => rows?.toggle(rowId, true));
      rereadAfter(error);
      if (!saidLate(error) && !showFieldFailure(form, error) && error instanceof Error) setFailure(error);
      return;
    }
    saidLate.answered();
    toast.success("Dados salvos.");
    onClose();
  });

  async function readAgain() {
    const current = await onReload();
    if (!current) return;
    const typed = form.getValues("description");
    form.reset({ description: current.description ?? "" });
    form.setValue("description", typed, { shouldDirty: true });
    // Read again twice, the person still has to see what changed the first time.
    setChanged((before) => changedText(deal.description, current.description) ?? before);
    setFailure(undefined);
    // `reset` lets go of the fields until the next render, so `setFocus` finds none.
    textRef.current?.focus();
  }

  return (
    <form
      ref={formRef}
      noValidate
      data-slot="description-form"
      data-sending={isSubmitting || undefined}
      data-typed={(isDirty && !isSubmitting) || undefined}
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isSubmitting) void submit();
      }}
    >
      {failure && <SaveFailure error={failure} onReload={readAgain} keepsTyped />}
      <FormField label={title} help={changed && changedHelp(changed)} error={errors.description?.message}>
        {(control) => <Textarea {...control} {...form.register("description")} autoFocus className="min-h-32" />}
      </FormField>
      <SavedText changed={changed} />
      <TermsChanged dirty={isDirty} />
      <div className="flex gap-2 large-text:flex-wrap">
        <Button type="submit" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isSubmitting}>
          {isSubmitting ? "Salvando…" : "Salvar"}
        </Button>
        <Button
          ref={cancelRef}
          type="button"
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => {
            if (isDirty) setAsking(true);
            else onClose();
          }}
        >
          Cancelar
        </Button>
      </div>
      <LeaveDialog
        open={isQuestion}
        onStay={() => {
          setAsking(false);
          setExit(undefined);
          setNext(undefined);
        }}
        onLeave={() => {
          flushSync(onClose);
          if (exit) router.push(exit);
          next?.();
        }}
        fallbackFocus={cancelRef}
        returnFocus={next && textRef}
        title="Descartar o que você digitou?"
        description={
          next
            ? "A descrição não foi salva. Se o cliente ou o negócio sair da imobiliária, ela se perde. Para guardar, volte e salve antes."
            : "O que você digitou será perdido."
        }
        leaveLabel="Descartar"
      />
    </form>
  );
}
