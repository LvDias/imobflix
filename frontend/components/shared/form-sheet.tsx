"use client";

import { cn } from "cn";
import { createContext, useCallback, useContext, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { ApiError } from "@/lib/api/client";
import { useMediaQuery } from "@/lib/use-media-query";
import { failureText, isTermsOutdated } from "./failure-text";
import { LeaveDialog } from "./leave-dialog";
import { changeNotSaved } from "./messages";
import { SubmitButton } from "./submit-button";
import { TermsChanged } from "./terms-watch";

const AskBeforeClosing = createContext<(asks: boolean) => void>(() => {});
const SheetState = createContext({ open: true, asking: false, title: "" });

const discardQuestion = {
  title: "Descartar o que você digitou?",
  description: "O que você digitou será perdido.",
  leaveLabel: "Descartar",
};

// The sheet around asks before closing. A question on the screen leaves when there is nothing to ask any more.
export function useAskBeforeClosing(asks: boolean) {
  const setAsks = useContext(AskBeforeClosing);
  useLayoutEffect(() => {
    if (!asks) return;
    setAsks(true);
    return () => setAsks(false);
  }, [asks, setAsks]);
}

// Closed, or asking whether to discard.
export function useLeavingSheet() {
  const { open, asking } = useContext(SheetState);
  return asking || !open;
}

export function lateText(error: Error) {
  const stale = error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
  return stale ? changeNotSaved : failureText(error);
}

// The request may have been done: the answer was lost.
export const isUnconfirmed = (error: Error) =>
  !isTermsOutdated(error) && (!(error instanceof ApiError) || error.status >= 500);

// Says in a notice that a request failed when its sheet was discarded while sending. False while the form can still show it.
// `unconfirmed` takes the place of the failure when repeating the request blindly would be wrong.
export function useLateFailure(unconfirmed?: string) {
  const { open, title } = useContext(SheetState);
  const closed = useRef(false);
  useLayoutEffect(() => {
    closed.current = !open;
    return () => {
      closed.current = true;
    };
  }, [open]);
  return (error: unknown, unconfirmedNow = unconfirmed) => {
    if (closed.current && error instanceof Error && unconfirmedNow && isUnconfirmed(error)) toast.error(unconfirmedNow);
    else if (closed.current && error instanceof Error) {
      toast.error(lateText(error), { description: `O envio de “${title}” falhou depois que você fechou.` });
    }
    return closed.current;
  };
}

export function FormSheet({
  trigger,
  title,
  description,
  open,
  startsAtTitle = false,
  readOnly = false,
  roomy = false,
  question = discardQuestion,
  onOpenChange,
  onCloseAutoFocus,
  titleRef: givenRef,
  children,
}: {
  trigger?: React.ReactElement;
  title: string;
  description?: string;
  open: boolean;
  startsAtTitle?: boolean;
  // Nothing to focus inside: the content itself takes the focus, so the keyboard can scroll it.
  readOnly?: boolean;
  // Fields side by side, when the screen has room.
  roomy?: boolean;
  question?: { title: string; description: string; leaveLabel: string; stayLabel?: string };
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus?: (event: Event) => void;
  // For who takes the focus there.
  titleRef?: React.RefObject<HTMLHeadingElement | null>;
  children: React.ReactNode;
}) {
  const wide = useMediaQuery("(min-width: 768px)");
  const ownRef = useRef<HTMLHeadingElement>(null);
  const titleRef = givenRef ?? ownRef;
  const dirty = useRef(false);
  const [asking, setAsking] = useState(false);
  const setAsks = useCallback((asks: boolean) => {
    dirty.current = asks;
    if (!asks) setAsking(false);
  }, []);
  // A save that finishes behind the question closes the sheet: the next opening must not ask.
  if (!open && asking) setAsking(false);
  return (
    <Sheet
      open={open}
      onOpenChange={(next) => {
        if (!next && dirty.current) setAsking(true);
        else onOpenChange(next);
      }}
    >
      {trigger && <SheetTrigger asChild>{trigger}</SheetTrigger>}
      <SheetContent
        side={wide ? "right" : "bottom"}
        className={cn("max-h-dvh gap-0 pb-[env(safe-area-inset-bottom)] md:w-full md:max-w-[30rem]", roomy && "lg:max-w-[48rem]")}
        onOpenAutoFocus={(event) => {
          if (!startsAtTitle) return;
          event.preventDefault();
          titleRef.current?.focus();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
        onInteractOutside={(event) => {
          if (event.target instanceof Element && event.target.closest("[data-sonner-toaster]")) event.preventDefault();
        }}
        {...(!description && { "aria-describedby": undefined })}
      >
        <SheetHeader className="pr-14">
          <SheetTitle ref={titleRef} tabIndex={-1} className="wrap-anywhere">
            {title}
          </SheetTitle>
          {description && <SheetDescription>{description}</SheetDescription>}
        </SheetHeader>
        <div
          {...(readOnly && { role: "region", "aria-label": title, tabIndex: 0 })}
          className="min-h-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring scroll-pt-10 scroll-pb-40 space-y-6 overflow-y-auto px-4 pt-1 pb-6 in-data-account-changed:scroll-pt-0 in-data-account-changed:scroll-pb-[min(272px,50dvh)] in-data-account-changed:pb-[min(272px,50dvh)]"
        >
          <SheetState value={{ open, asking, title }}>
            <AskBeforeClosing value={setAsks}>{children}</AskBeforeClosing>
          </SheetState>
        </div>
        <LeaveDialog
          open={asking}
          onStay={() => setAsking(false)}
          onLeave={() => {
            setAsking(false);
            onOpenChange(false);
          }}
          fallbackFocus={titleRef}
          {...question}
        />
      </SheetContent>
    </Sheet>
  );
}

export function FormSheetFooter({
  form,
  destructive,
  dirty,
  pending,
  pendingLabel = "Salvando…",
  cancelLabel = "Cancelar",
  describedBy,
  children = "Salvar",
}: {
  form?: string;
  destructive?: boolean;
  dirty: boolean;
  pending: boolean;
  pendingLabel?: string;
  cancelLabel?: string;
  describedBy?: string;
  children?: React.ReactNode;
}) {
  useAskBeforeClosing(dirty);
  return (
    <>
      <TermsChanged dirty={dirty} />
      <div
        data-dirty={dirty || undefined}
        className="sticky -bottom-6 in-data-account-changed:static -mx-4 -mb-6 grid grid-cols-[repeat(2,minmax(min-content,1fr))] gap-2 border-t bg-background p-4"
      >
        <SubmitButton form={form} destructive={destructive} pending={pending} pendingLabel={pendingLabel} describedBy={describedBy}>
          {children}
        </SubmitButton>
        <SheetClose asChild>
          <Button variant="outline" type="button" className="h-11 w-full">
            {cancelLabel}
          </Button>
        </SheetClose>
      </div>
    </>
  );
}
