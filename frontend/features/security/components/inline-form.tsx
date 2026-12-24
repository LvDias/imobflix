import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { focusOnPage } from "./use-form-focus";

export const buttonClass = "h-11 w-full md:h-9 md:w-auto";

const focusFirstInput = (form: HTMLFormElement | null) => focusOnPage(form?.querySelector("input"));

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
  return (
    <form
      ref={focusOnOpen ? focusFirstInput : undefined}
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
      {alert && <FormAlert>{alert}</FormAlert>}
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
