"use client";

import { ArrowLeft } from "lucide-react";
import { cn } from "cn";
import { useContext, useEffect, useId, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { FieldValues, Path, UseFormReturn } from "react-hook-form";
import { Button } from "@/components/ui/button";
import { SheetClose } from "@/components/ui/sheet";
import { SheetPage, useAskBeforeClosing } from "./form-sheet";
import { SubmitButton } from "./submit-button";
import { TermsChanged } from "./terms-watch";

export type FormStep = {
  title: string;
  // Only when nothing mandatory is left after this step, which then can save: what may come later, and where.
  later?: string;
  content: React.ReactNode;
};

// One form, sent once at the end. `fields` has the names of each step, in the order of the screen.
export function useFormSteps<Values extends FieldValues, Output>(
  form: UseFormReturn<Values, unknown, Output>,
  fields: readonly (readonly Path<Values>[])[],
) {
  const [current, setCurrent] = useState(0);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { clearErrors, getFieldState, subscribe } = form;
  const { isSubmitted } = form.formState;

  // Before the first save, the form does not check again what is typed: a message of "Continuar" would stay there.
  useEffect(() => {
    if (isSubmitted) return;
    return subscribe({
      formState: { values: true },
      callback: ({ name }) => {
        if (name && getFieldState(name as Path<Values>).error) clearErrors(name as Path<Values>);
      },
    });
  }, [clearErrors, getFieldState, isSubmitted, subscribe]);

  function show(step: number) {
    flushSync(() => setCurrent(step));
    headingRef.current?.focus();
  }

  return {
    current,
    headingRef,
    back: () => show(current - 1),
    // For the submit of the form, which is also the Enter key: it saves only in the last step.
    async submit(save: () => unknown) {
      if (current === fields.length - 1) return save();
      if (await form.trigger(fields[current], { shouldFocus: true })) show(current + 1);
    },
    // After a refusal, of the form or of the API: a field in another step could not take the focus.
    showProblem() {
      const hasProblem = (name: Path<Values>) => getFieldState(name).error !== undefined;
      const step = fields.findIndex((names) => names.some(hasProblem));
      if (step < 0) return;
      flushSync(() => setCurrent(step));
      form.setFocus(fields[step].find(hasProblem)!);
      // Of a group of radios that is the first one, and what was refused is the chosen one. After the timer of `setFocus`.
      setTimeout(() => document.activeElement?.closest("[role=radiogroup]")?.querySelector<HTMLElement>("input:checked:not([aria-hidden])")?.focus());
    },
  };
}

export type FormStepsControl = ReturnType<typeof useFormSteps>;

// As long as the second press of a double click takes.
const doubleClick = 500;

// For the main button of a step, which is born where the one just pressed was: a double press would skip a step unseen, or
// save. Really disabled, so that Enter in a field waits too. The focus is already on the title of the step.
export function useEarlyStep<Step>(current: Step, first: Step = current) {
  const [ready, setReady] = useState(first);
  useEffect(() => {
    const timer = setTimeout(() => setReady(() => current), doubleClick);
    return () => clearTimeout(timer);
  }, [current]);
  return ready !== current;
}

// Every step stays in the document, so going back loses nothing, and the still copy of the page shows all of them.
export function FormSteps({
  control: { current, headingRef, back },
  steps,
  dirty,
  pending,
  saveLabel = "Salvar",
  pendingLabel = "Salvando…",
  onSave,
  footer,
}: {
  control: Pick<FormStepsControl, "current" | "headingRef" | "back">;
  steps: FormStep[];
  dirty: boolean;
  pending: boolean;
  saveLabel?: string;
  pendingLabel?: string;
  onSave: () => void;
  // In place of the buttons, when nothing more can be saved.
  footer?: React.ReactNode;
}) {
  const id = useId();
  const page = useContext(SheetPage);
  useAskBeforeClosing(dirty);
  const isLast = current === steps.length - 1;
  const isEarly = useEarlyStep(current);
  const { title, later } = steps[current];
  return (
    <>
      <div className="space-y-3">
        <div className="flex min-h-11 flex-wrap items-center justify-between gap-x-3 md:min-h-9">
          <p id={`${id}-position`} className="text-sm text-muted-foreground tabular-nums">
            Etapa {current + 1} de {steps.length}
          </p>
          {current > 0 && (
            <Button variant="ghost" type="button" className="h-11 md:h-9" onClick={back}>
              <ArrowLeft aria-hidden />
              Voltar
            </Button>
          )}
        </div>
        <div className="flex gap-1" aria-hidden>
          {steps.map((_, index) => (
            <span key={index} className={cn("h-1 flex-1 rounded-full", index <= current ? "bg-primary" : "bg-muted")} />
          ))}
        </div>
        <h3
          ref={headingRef}
          tabIndex={-1}
          aria-describedby={`${id}-position`}
          className="scroll-mt-24 text-base font-semibold wrap-anywhere"
        >
          {title}
        </h3>
      </div>
      {steps.map((step, index) => (
        <div key={index} data-kept-hidden hidden={index !== current} className="space-y-6">
          {step.content}
        </div>
      ))}
      {later && (
        <p id={`${id}-later`} className="text-sm text-muted-foreground">
          {later}
        </p>
      )}
      <TermsChanged dirty={dirty} />
      {/* The buttons, as in FormSheetFooter: what watches the sheets finds them by these. */}
      {footer || (
        <div
          data-slot="form-sheet-footer"
          data-page={page}
          data-dirty={dirty || undefined}
          data-pending={pending || undefined}
          className="sticky -bottom-6 in-data-account-changed:static -mx-4 -mb-6 grid grid-cols-[repeat(2,minmax(min-content,1fr))] gap-2 border-t bg-background p-4 large-text:grid-cols-1"
        >
          {isLast ? (
            <SubmitButton pending={pending} pendingLabel={pendingLabel} disabled={isEarly}>
              {saveLabel}
            </SubmitButton>
          ) : (
            <Button type="submit" className="h-11 w-full disabled:opacity-100" aria-disabled={pending} disabled={isEarly}>
              Continuar
            </Button>
          )}
          {later && !isLast ? (
            <Button
              variant="outline"
              type="button"
              className="h-11 w-full"
              aria-disabled={pending}
              aria-describedby={`${id}-later`}
              onClick={() => {
                if (!pending) onSave();
              }}
            >
              {pending ? pendingLabel : saveLabel}
            </Button>
          ) : (
            <SheetClose asChild>
              <Button variant="outline" type="button" className="h-11 w-full">
                Cancelar
              </Button>
            </SheetClose>
          )}
        </div>
      )}
    </>
  );
}
