import { useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog, useWhenClosed } from "@/components/shared/confirm-dialog";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { focusNext, useRemovalLanding } from "@/components/shared/focus-next";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { dropDoubt, sayDoubt } from "@/components/shared/lasting-notice";
import { changeNotSaved } from "@/components/shared/messages";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";

const isStale = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

// `recordId` is of the rental: the doubt about it stays on the screen until the next answer.
export function useReportedWrite(recordId: string) {
  const [isPending, setIsPending] = useState(false);
  // Whether it was saved. The failure is said here, but the reason of a refusal that the caller shows.
  async function run(write: () => Promise<unknown>, notice: string, onRefused?: (reason: string) => void) {
    setIsPending(true);
    try {
      await write();
      dropDoubt(recordId);
      toast.success(notice);
      return true;
    } catch (error) {
      const isLost = error instanceof Error && isUnconfirmed(error);
      if (isLost) sayDoubt(recordId, maybeDone(error, "a mudança foi feita", "confira na locação antes de repetir"));
      else dropDoubt(recordId);
      if (onRefused && error instanceof ApiError && error.status === 409 && error.detail?.code === "refused") {
        onRefused(error.detail.message);
      } else if (error instanceof Error && !isLost) {
        toast.error(isStale(error) ? changeNotSaved : failureText(error));
      }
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
  recordId,
  label,
  about,
  pendingLabel,
  write,
  notice,
  landing,
  headingRef,
  isNext = false,
  ...dialog
}: {
  // As in `useReportedWrite`.
  recordId: string;
  label: string;
  about?: string;
  // The next thing to do on the screen: only one button at a time.
  isNext?: boolean;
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
  const { isPending, run } = useReportedWrite(recordId);
  const question = useWhenClosed();

  async function confirm() {
    const button = buttonRef.current;
    const target = button && landing(button);
    landingRef.current = target;
    const closed = question.closed();
    if (!(await run(write, notice))) return;
    // The answer may come while the question is still leaving, and then it gives the focus to the button or to the heading.
    await closed;
    const heading = headingRef.current;
    focusNext(document.activeElement === heading ? heading : button, target);
  }

  return (
    <ConfirmDialog
      {...dialog}
      trigger={
        <WriteButton ref={buttonRef} isPending={isPending} variant={isNext ? "default" : "outline"}>
          {isPending ? pendingLabel : label}
          {about && (
            <>
              {" "}
              <span className="sr-only">{about}</span>
            </>
          )}
        </WriteButton>
      }
      onConfirm={() => void confirm()}
      onClosed={question.onClosed}
      headingRef={headingRef}
    />
  );
}

// A question that stays open until the answer: a refusal is said in it, with only a way out.
export function ConfirmedRemoval({
  recordId,
  label,
  about,
  title,
  description,
  pendingLabel,
  write,
  notice,
  landing,
  headingRef,
  children,
}: Pick<
  React.ComponentProps<typeof ConfirmedWrite>,
  "recordId" | "label" | "about" | "title" | "description" | "pendingLabel" | "write" | "notice" | "landing" | "headingRef" | "children"
>) {
  const { isPending, run } = useReportedWrite(recordId);
  const [isOpen, setIsOpen] = useState(false);
  const [refusal, setRefusal] = useState<string>();
  const buttonRef = useRef<HTMLButtonElement>(null);
  const landingRef = useRef<HTMLElement>(null);

  async function remove() {
    let isRefused = false;
    // Before the answer: the list may be drawn without this button, and the question leaves with it.
    landingRef.current = buttonRef.current && landing(buttonRef.current);
    const wasRemoved = await run(write, notice, (reason) => {
      isRefused = true;
      setRefusal(reason);
    });
    if (!wasRemoved) landingRef.current = null;
    if (!isRefused) setIsOpen(false);
  }

  return (
    <>
      <WriteButton
        ref={buttonRef}
        isPending={isPending}
        onClick={() => {
          setRefusal(undefined);
          setIsOpen(true);
        }}
      >
        {label}
        {about && (
          <>
            {" "}
            <span className="sr-only">{about}</span>
          </>
        )}
      </WriteButton>
      <AlertDialog
        open={isOpen}
        onOpenChange={(next) => {
          if (!isPending) setIsOpen(next);
        }}
      >
        <AlertDialogContent
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            const target = landingRef.current ?? buttonRef.current;
            (target?.isConnected ? target : headingRef.current)?.focus();
          }}
        >
          <AlertDialogHeader>
            <AlertDialogTitle>{title}</AlertDialogTitle>
            {refusal ? (
              <AlertDialogDescription key="refusal" ref={focusOnMount} tabIndex={-1} className="text-foreground">
                {refusal}
              </AlertDialogDescription>
            ) : (
              <AlertDialogDescription>{description}</AlertDialogDescription>
            )}
          </AlertDialogHeader>
          {!refusal && children}
          <AlertDialogFooter>
            <AlertDialogCancel className="h-11 md:h-9">{refusal ? "Fechar" : "Cancelar"}</AlertDialogCancel>
            {!refusal && (
              <AlertDialogAction
                variant="destructive"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={isPending}
                onClick={(event) => {
                  event.preventDefault();
                  // Still on the screen while it leaves.
                  if (isOpen && !isPending) void remove();
                }}
              >
                {isPending ? pendingLabel : label}
              </AlertDialogAction>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
