import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { changeNotSaved } from "@/components/shared/messages";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";

const isStale = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

export function useReportedWrite() {
  const [isPending, setIsPending] = useState(false);
  // Whether it was saved. The failure is said here, but the reason of a refusal that the caller shows.
  async function run(write: () => Promise<unknown>, notice: string, onRefused?: (reason: string) => void) {
    setIsPending(true);
    try {
      await write();
      toast.success(notice);
      return true;
    } catch (error) {
      if (onRefused && error instanceof ApiError && error.status === 409 && error.detail?.code === "refused") {
        onRefused(error.detail.message);
      } else if (error instanceof Error) toast.error(isStale(error) ? changeNotSaved : failureText(error));
      return false;
    } finally {
      setIsPending(false);
    }
  }
  return { isPending, run };
}

export function WriteButton({ isPending, onClick, ...props }: React.ComponentProps<typeof Button> & { isPending: boolean }) {
  return (
    <Button
      variant="outline"
      {...props}
      className="h-11 aria-disabled:opacity-50 md:h-9"
      aria-disabled={isPending}
      onClick={(event) => {
        if (isPending) event.preventDefault();
        else onClick?.(event);
      }}
    />
  );
}

// A button that asks first and saves at once, and that leaves the screen with what it changed.
export function ConfirmedWrite({
  label,
  about,
  pendingLabel,
  write,
  notice,
  landing,
  headingRef,
  ...dialog
}: {
  label: string;
  about?: string;
  pendingLabel: string;
  title: string;
  description: string;
  confirmLabel: string;
  destructive?: boolean;
  write: () => Promise<unknown>;
  notice: string;
  // Where the focus goes after it is saved, looked for while the button is still there.
  landing: (button: HTMLElement) => HTMLElement | null;
  headingRef: React.RefObject<HTMLElement | null>;
  children?: React.ReactNode;
}) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  // Refused because it was already done elsewhere, the button leaves too, and only when the list is drawn again.
  const landingRef = useRemovalLanding();
  const { isPending, run } = useReportedWrite();

  async function confirm() {
    const button = buttonRef.current;
    landingRef.current = button && landing(button);
    if (!(await run(write, notice))) return;
    if (document.activeElement === document.body || document.activeElement === button) landingRef.current?.focus();
  }

  return (
    <ConfirmDialog
      {...dialog}
      trigger={
        <WriteButton ref={buttonRef} isPending={isPending}>
          {isPending ? pendingLabel : label}
          {about && <span className="sr-only"> {about}</span>}
        </WriteButton>
      }
      onConfirm={() => void confirm()}
      headingRef={headingRef}
    />
  );
}
