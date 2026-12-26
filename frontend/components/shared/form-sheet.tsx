"use client";

import { cn } from "cn";
import {
  createContext,
  Fragment,
  useCallback,
  useContext,
  useEffect,
  useEffectEvent,
  useInsertionEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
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
import { useJustOpened } from "@/lib/use-just-opened";
import { useMediaQuery } from "@/lib/use-media-query";
import { useVisibleArea } from "@/lib/use-visible-area";
import { failureText, isStale, isTermsOutdated } from "./failure-text";
import { dropDoubt, lastingNotice, sayDoubt } from "./lasting-notice";
import { LeaveDialog } from "./leave-dialog";
import { changeNotSaved } from "./messages";
import { SubmitButton } from "./submit-button";
import { TermsChanged } from "./terms-watch";
import { mayBeSaved, onSheetsLost, sheetWasRefused } from "./text-loss";

// Next keeps the pages left behind in the document, with their sheets: this tells of which page a sheet is.
export const SheetPage = createContext<string | undefined>(undefined);
// A new number closes every sheet of the page, without asking about what was typed.
export const SheetsClosed = createContext(0);
const AskBeforeClosing = createContext<(asks: boolean) => void>(() => {});
const SheetState = createContext<{
  open: boolean;
  asking: boolean;
  title: string;
  startOver: () => void;
  refused: (error?: unknown, unconfirmed?: string) => void;
  leaveFor: (go: () => void) => void;
}>({ open: true, asking: false, title: "", startOver: () => {}, refused: () => {}, leaveFor: (go) => go() });
const asksForSheet = () => new URLSearchParams(window.location.search).has("novo");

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

// For what leads from the sheet to another place: it asks as closing does, and goes there once the sheet is closed.
export function useLeaveSheetFor() {
  return useContext(SheetState).leaveFor;
}

type SheetPlace = "shown" | "hidden" | "closed" | "gone";

// Where an answer finds the form: on screen, on a page left behind that Next keeps hidden, in a sheet that was closed, or
// gone while the person was on its page.
export function useSheetPlace() {
  const { open } = useContext(SheetState);
  const isShown = useRef(false);
  const isClosed = useRef(false);
  const isGone = useRef(false);
  // Hiding a page does not undo this one, and it goes before the others.
  useInsertionEffect(() => {
    isGone.current = false;
    return () => {
      isGone.current = isShown.current;
    };
  }, []);
  useLayoutEffect(() => {
    isClosed.current = !open;
  }, [open]);
  useLayoutEffect(() => {
    isShown.current = true;
    return () => {
      isShown.current = false;
    };
  }, []);
  return (): SheetPlace => {
    if (isClosed.current) return "closed";
    if (isGone.current) return "gone";
    return isShown.current ? "shown" : "hidden";
  };
}

// For a form that shows a failure by itself, without useLateFailure: it says so as soon as it takes the failure.
// With the error of what was typed, a page that takes the sheet away knows whether it may have been saved.
export function useSheetRefused() {
  return useContext(SheetState).refused;
}

// For what comes after a success and changes the address, which is of the page on screen. On a page left behind it does
// not happen: `onReturn` runs when that page is shown again. In a sheet that was closed, nothing is left to do.
// It has to be called inside the sheet, or it takes the next one for the one that was sent.
export function useAfterSuccess() {
  const placeOf = useSheetPlace();
  const { startOver } = useContext(SheetState);
  const waiting = useRef<(() => void)[]>([]);
  const cameBackTo = useRef("");
  const isInAddress = useRef(false);
  // Hiding a page does not undo this one: it hears the button of the browser that brings the page back.
  useInsertionEffect(() => {
    const note = () => {
      cameBackTo.current = window.location.href;
    };
    window.addEventListener("popstate", note);
    return () => window.removeEventListener("popstate", note);
  }, []);
  useEffect(() => {
    const wasInAddress = isInAddress.current;
    // The address that brings the page back may start the sheet over, and this form goes away.
    const timer = setTimeout(() => {
      if (waiting.current.length === 0) return;
      const ends = waiting.current.splice(0);
      // A link that asks for the sheet wants an empty one, and not the one that was saved.
      if (wasInAddress && asksForSheet() && cameBackTo.current !== window.location.href) return startOver();
      for (const end of ends) end();
    });
    return () => {
      clearTimeout(timer);
      cameBackTo.current = "";
    };
  }, [startOver]);
  useEffect(() => {
    isInAddress.current = asksForSheet();
  });
  return (onShown: () => void, onReturn: () => void) => {
    const place = placeOf();
    if (place === "shown") onShown();
    if (place === "hidden") waiting.current.push(onReturn);
  };
}

export function lateText(error: Error) {
  return isStale(error) ? changeNotSaved : failureText(error);
}

const failedBefore = new WeakSet<Error>();

// For what a form reads before it sends anything, such as who is already registered: when that fails, nothing was saved.
export async function beforeSending<Answer>(reading: Promise<Answer>) {
  try {
    return await reading;
  } catch (error) {
    if (error instanceof Error) failedBefore.add(error);
    throw error;
  }
}

// The request may have been done: the answer was lost.
export const isUnconfirmed = (error: Error) => {
  if (failedBefore.has(error) || isTermsOutdated(error)) return false;
  // `server_busy` is answered before anything is read, and says by itself what to do.
  return !(error instanceof ApiError) || (error.status >= 500 && error.detail?.code !== "server_busy");
};
const ifUnconfirmed = (error: unknown, text: string | undefined) => (error instanceof Error && isUnconfirmed(error) ? text : undefined);

// After a lost answer, what is behind the form may be old: it is read again when the form goes away, and not before, because
// under the open form it would take what was typed.
export function useRereadAfterDoubt(reread: () => Promise<unknown>) {
  const isUnsure = useRef(false);
  const isGone = useRef(false);
  const read = useEffectEvent(() => {
    void reread().catch(() => {});
  });
  useEffect(() => {
    isGone.current = false;
    return () => {
      isGone.current = true;
      if (isUnsure.current) read();
      isUnsure.current = false;
    };
  }, []);
  return (error: unknown) => {
    if (!(error instanceof Error) || !isUnconfirmed(error)) return;
    if (isGone.current) void reread().catch(() => {});
    else isUnsure.current = true;
  };
}

const howLate = { shown: "", gone: "", closed: " depois que você fechou", hidden: " depois que você saiu da página" };

// Tells which form it was, in the notice of a failure.
export function useLateDescription(name?: string) {
  const { title } = useContext(SheetState);
  return (place: SheetPlace) => `O envio de “${name ?? title}” falhou${howLate[place]}.`;
}

// The same for a sending that may have been saved.
export function useUnconfirmedText() {
  return mayBeSaved(useContext(SheetState).title);
}

// Says in a notice that a request failed when nobody can see it in the form. True when the form is not there any more. On a page left
// behind the form is still there, so it keeps the failure too, for whoever comes back.
// After a lost answer nobody knows whether it failed: `unconfirmed` says what to check, and is false for an answer that says by
// itself that nothing was done; its notice stays, because who closed the form is not looking. `name` and `formRef` are for a form that is
// not in a sheet. `recordId` is of what the form edits: the next answer about it takes the notice away, and the form calls `answered` when
// it saves. What creates has none, because another creation answers nothing about the first.
export function useLateFailure(
  unconfirmed?: string,
  { name, formRef, recordId }: { name?: string; formRef?: React.RefObject<HTMLFormElement | null>; recordId?: string } = {},
) {
  const { title } = useContext(SheetState);
  const describe = useLateDescription(name);
  const placeOf = useSheetPlace();
  const refused = useSheetRefused();
  // React lets go of the ref when the page is left behind, with the form still in the document.
  const form = useRef<HTMLFormElement>(null);
  useLayoutEffect(() => {
    form.current = formRef?.current ?? null;
  });
  const key = recordId && `${recordId}-${name ?? title}`;
  // Of a try without an answer, until one is saved. A refusal of the next does not settle it: the first may have been saved,
  // and be what refuses the second.
  const doubt = useRef<{ recordId?: string; text: string }>(undefined);
  const answered = () => {
    doubt.current = undefined;
    if (key) dropDoubt(key);
  };
  const sayMayBeSaved = (text: string) => (key ? sayDoubt(key, text) : toast.error(text, lastingNotice));
  const say = (error: unknown, unconfirmedNow: string | false | undefined = unconfirmed ?? mayBeSaved(name ?? title)) => {
    if (error instanceof ApiError && [404, 409].includes(error.status) && key) dropDoubt(key);
    const isNotFound = error instanceof ApiError && error.status === 404;
    const isLost = error instanceof Error && unconfirmedNow && isUnconfirmed(error);
    if (isLost) doubt.current = { recordId, text: unconfirmedNow };
    const earlier = doubt.current?.recordId === recordId ? doubt.current?.text : undefined;
    const place = placeOf();
    if (place === "shown" || place === "hidden") {
      const said = unconfirmedNow || undefined;
      if (formRef) sheetWasRefused(form.current, ifUnconfirmed(error, said));
      else refused(error, said);
    }
    if (place === "shown") return false;
    if (isLost) sayMayBeSaved(unconfirmedNow);
    else if (error instanceof Error && earlier && !isNotFound) {
      // Why this one was refused passes, and what became of the first stays.
      if (!isStale(error)) toast.error(failureText(error));
      sayMayBeSaved(earlier);
    } else if (error instanceof Error) toast.error(lateText(error), { description: describe(place) });
    return place !== "hidden";
  };
  say.answered = answered;
  return say;
}

export function FormSheet({
  trigger,
  title,
  noticeName = title,
  description,
  open,
  startsAtTitle = false,
  returnsToChoice = false,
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
  // What the notices call it, when the title has the name of a person: they may stay after the person who reads them
  // cannot see that one any more.
  noticeName?: string;
  description?: string;
  open: boolean;
  startsAtTitle?: boolean;
  // The first field is a choice, which a key does not erase: whoever comes back to the page finds the focus on it.
  returnsToChoice?: boolean;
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
  const { height, below, style: beside } = useVisibleArea();
  const hasKeyboard = beside !== undefined;
  const ownRef = useRef<HTMLHeadingElement>(null);
  const titleRef = givenRef ?? ownRef;
  const dirty = useRef(false);
  const isShown = useRef(false);
  const [asking, setAsking] = useState(false);
  const [turn, setTurn] = useState(0);
  const startOver = useCallback(() => {
    setAsking(false);
    setTurn((last) => last + 1);
  }, []);
  // The last one: React lets go of a ref when the page is left behind, with the sheet still in the document.
  const body = useRef<HTMLDivElement>(null);
  const keepBody = useCallback((element: HTMLDivElement | null) => {
    if (element) body.current = element;
  }, []);
  const refused = useCallback(
    (error?: unknown, unconfirmed = mayBeSaved(noticeName)) =>
      sheetWasRefused(body.current?.querySelector("[data-slot=form-sheet-footer]"), ifUnconfirmed(error, unconfirmed)),
    [noticeName],
  );
  // The sheet gets shorter after Safari has shown the field that was touched, and may leave it under the buttons.
  useLayoutEffect(() => {
    if (hasKeyboard && body.current?.contains(document.activeElement)) document.activeElement?.scrollIntoView({ block: "nearest" });
  }, [hasKeyboard, height]);
  // The page was left with the sheet open. A field with autoFocus takes the first opening without onOpenAutoFocus.
  const wasLeftOpen = useRef(false);
  useLayoutEffect(() => {
    if (!open) wasLeftOpen.current = false;
    return () => {
      wasLeftOpen.current = open;
    };
  }, [open]);
  const wanted = useRef<() => void>(undefined);
  const goes = useRef<() => void>(undefined);
  const leaveFor = (go: () => void) => {
    wanted.current = go;
    if (dirty.current) return setAsking(true);
    goes.current = go;
    onOpenChange(false);
  };
  const closed = useContext(SheetsClosed);
  const seen = useRef(closed);
  const close = useEffectEvent(() => {
    if (seen.current !== closed && open) onOpenChange(false);
    seen.current = closed;
  });
  useEffect(() => close(), [closed]);
  const page = useContext(SheetPage);
  const closeLost = useEffectEvent((lost: string) => {
    if (lost === page && open) onOpenChange(false);
  });
  useEffect(() => onSheetsLost((lost) => closeLost(lost)), []);
  const setAsks = useCallback((asks: boolean) => {
    dirty.current = asks;
    // Hiding the page undoes the effects of the form too, after the ones here: that takes no question away.
    if (!asks && isShown.current) setAsking(false);
  }, []);
  useLayoutEffect(() => {
    isShown.current = true;
    // Back on the page, the form has already said whether there is still something to ask.
    if (!dirty.current) setAsking(false);
    return () => {
      isShown.current = false;
    };
  }, []);
  // A save that finishes behind the question closes the sheet: the next opening must not ask.
  if (!open && asking) setAsking(false);
  return (
    <Sheet
      open={open}
      onOpenChange={(next) => {
        if (!next) wanted.current = undefined;
        if (!next && dirty.current) setAsking(true);
        else onOpenChange(next);
      }}
    >
      {trigger && <SheetTrigger asChild>{trigger}</SheetTrigger>}
      <SheetContent
        side={wide ? "right" : "bottom"}
        style={wide || !hasKeyboard ? beside : { maxHeight: height, bottom: below }}
        className={cn("max-h-dvh gap-0 pb-[env(safe-area-inset-bottom)] md:w-full md:max-w-[30rem]", roomy && "lg:max-w-[48rem]")}
        onOpenAutoFocus={(event) => {
          // Also when Next shows the page again: a failure that arrived meanwhile comes first.
          const content = event.target instanceof HTMLElement ? event.target : undefined;
          const refused = wasLeftOpen.current ? "[data-slot=save-failure], [aria-invalid=true]" : "[data-slot=save-failure]";
          const failure = content?.querySelector<HTMLElement>(refused);
          // The field that had the focus comes back selected, and one key would erase it.
          if (!startsAtTitle && !failure && (!wasLeftOpen.current || returnsToChoice)) return;
          event.preventDefault();
          failure?.focus();
          // A field in a closed part does not take it.
          if (!failure || document.activeElement !== failure) titleRef.current?.focus();
        }}
        onCloseAutoFocus={(event) => {
          onCloseAutoFocus?.(event);
          // Also when Next hides the page, with the sheet still open.
          if (open) return;
          goes.current?.();
          goes.current = undefined;
        }}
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
          ref={keepBody}
          // A sheet stays on the screen while it leaves, and a second press would send again. Only what is inside: the sheet
          // still takes the press, which would otherwise reach the page behind it.
          inert={!open}
          // With the phone on its side and the keyboard open, buttons that stay on the screen would cover the field.
          data-low={(hasKeyboard && height < 240) || undefined}
          {...(readOnly && { role: "region", "aria-label": title, tabIndex: 0 })}
          className="min-h-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring scroll-pt-10 scroll-pb-40 space-y-6 overflow-y-auto px-4 pt-1 pb-6 in-data-account-changed:scroll-pt-0 in-data-account-changed:scroll-pb-[calc(min(272px,50dvh)+26px)] in-data-account-changed:pb-[calc(min(272px,50dvh)+26px)] data-low:scroll-py-4 data-low:[&_.sticky]:static"
        >
          <SheetState value={{ open, asking, title: noticeName, startOver, refused, leaveFor }}>
            <AskBeforeClosing value={setAsks}>
              <Fragment key={turn}>{children}</Fragment>
            </AskBeforeClosing>
          </SheetState>
        </div>
        <LeaveDialog
          open={asking}
          onStay={() => setAsking(false)}
          onLeave={() => {
            setAsking(false);
            goes.current = wanted.current;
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
  isChecking = false,
  pendingLabel = "Salvando…",
  cancelLabel = "Cancelar",
  describedBy,
  disabled,
  children = "Salvar",
}: {
  form?: string;
  destructive?: boolean;
  dirty: boolean;
  pending: boolean;
  // The button waits for a reading: nothing was sent.
  isChecking?: boolean;
  pendingLabel?: string;
  cancelLabel?: string;
  describedBy?: string;
  disabled?: boolean;
  children?: React.ReactNode;
}) {
  const page = useContext(SheetPage);
  const justOpened = useJustOpened();
  useAskBeforeClosing(dirty);
  return (
    <>
      <TermsChanged dirty={dirty} />
      <div
        data-slot="form-sheet-footer"
        data-page={page}
        data-dirty={dirty || undefined}
        data-pending={(pending && !isChecking) || undefined}
        className="sticky -bottom-6 in-data-account-changed:static -mx-4 -mb-6 grid grid-cols-[repeat(2,minmax(min-content,1fr))] gap-2 border-t bg-background p-4 large-text:grid-cols-1"
      >
        <SubmitButton form={form} destructive={destructive} pending={pending} pendingLabel={pendingLabel} describedBy={describedBy} disabled={disabled} justOpened={justOpened}>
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
