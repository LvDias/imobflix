"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { isGone } from "@/features/customers/shared/components/is-gone";
import { useLeadFormWrites, type LeadForm } from "../api/use-lead-forms";
import { changedElsewhere } from "./changed-elsewhere";

// A form saved before the notice only gains it when the person asks, because the code of the site has to be pasted again.
export function AddNotice({
  form,
  headingRef,
  onAdded,
  onGone = () => void toast.error(changedElsewhere),
}: {
  form: LeadForm;
  headingRef: React.RefObject<HTMLElement | null>;
  onAdded: (saved: LeadForm) => void;
  onGone?: () => Promise<void> | void;
}) {
  const { update } = useLeadFormWrites();
  const [busy, setBusy] = useState(false);
  const dialogClosed = useRef(() => {});

  async function add() {
    setBusy(true);
    const closed = new Promise<void>((resolve) => (dialogClosed.current = resolve));
    try {
      const saved = await update(form, { update_notice: true });
      await closed;
      onAdded(saved);
    } catch (error) {
      if (isGone(error)) {
        await closed;
        await onGone();
      } else if (error instanceof Error) toast.error(failureText(error));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ConfirmDialog
      trigger={
        <Button
          variant="outline"
          className="h-auto min-h-11 whitespace-normal aria-disabled:opacity-50 md:min-h-9"
          aria-disabled={busy}
          onClick={(event) => {
            if (busy) event.preventDefault();
          }}
        >
          Incluir o aviso de privacidade <span className="sr-only">{form.name}</span>
        </Button>
      }
      title="Incluir o aviso no formulário?"
      description="O código do site muda, e você precisa colar de novo. O texto de autorização continua o mesmo."
      confirmLabel="Incluir aviso"
      destructive={false}
      onConfirm={() => void add()}
      onClosed={() => dialogClosed.current()}
      headingRef={headingRef}
    />
  );
}
