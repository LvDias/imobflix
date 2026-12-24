import { useCallback, useRef } from "react";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { focusOnPage } from "./use-form-focus";

export const buttonClass = "h-11 w-full md:h-9 md:w-auto";

export function InlineForm({
  alert,
  pending,
  submitLabel,
  pendingLabel,
  destructive = false,
  focusOnOpen = true,
  secondary,
  label,
  describedBy,
  onSubmit,
  onCancel,
  children,
}: {
  alert?: React.ReactNode;
  pending: boolean;
  submitLabel: string;
  pendingLabel: string;
  destructive?: boolean;
  focusOnOpen?: boolean;
  secondary?: React.ReactNode;
  /** Screen readers only say the description of a form that has a name. */
  label?: string;
  describedBy?: string;
  onSubmit: React.FormEventHandler<HTMLFormElement>;
  onCancel: () => void;
  children: React.ReactNode;
}) {
  const formRef = useRef<HTMLFormElement>(null);
  const open = useCallback(
    (form: HTMLFormElement | null) => {
      formRef.current = form;
      if (focusOnOpen) focusOnPage(form?.querySelector("input"));
    },
    [focusOnOpen],
  );
  // A form that opens with a notice keeps the focus it gives on opening.
  const focusRefusal = useCallback((notice: HTMLDivElement | null) => {
    if (formRef.current) focusOnPage(notice);
  }, []);
  return (
    <form
      ref={open}
      noValidate
      method="post"
      aria-label={label}
      aria-describedby={describedBy}
      onSubmit={(event) => {
        if (pending) event.preventDefault();
        else onSubmit(event);
      }}
      className="space-y-4"
    >
      {alert && !pending && (
        <div ref={focusRefusal} tabIndex={-1}>
          <FormAlert>{alert}</FormAlert>
        </div>
      )}
      {children}
      <div className="flex flex-col gap-2 md:flex-row">
        <Button
          type="submit"
          variant={destructive ? "destructive" : "default"}
          className={buttonClass}
          aria-disabled={pending}
        >
          {pending ? pendingLabel : submitLabel}
        </Button>
        {secondary}
        <Button
          type="button"
          variant="outline"
          className={buttonClass}
          aria-disabled={pending}
          onClick={pending ? undefined : onCancel}
        >
          Cancelar
        </Button>
      </div>
    </form>
  );
}
