"use client";

import { createContext, useCallback, useContext, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { usePathname } from "next/navigation";
import { focusManager, useIsMutating } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { focusNext } from "@/components/shared/focus-next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { startDepartureKey, termsPath, useCurrentUser } from "@/lib/session";
import { focusOnMount } from "./failure-text";
import { FormAlert } from "./form-alert";
import { opensBeforeTerms, openTerms } from "./use-new-terms-first";
import { useUnsavedText } from "./use-unsaved-text";

type Terms = { outdated: boolean; isSaid: boolean; say: () => () => void };
const TermsContext = createContext<Terms>({ outdated: false, isSaid: false, say: () => () => {} });

// Counts the notices on the screen. A page that Next keeps hidden runs the cleanup, so its own do not count.
function useSaying(shown: boolean) {
  const { say } = useContext(TermsContext);
  useLayoutEffect(() => (shown ? say() : undefined), [say, shown]);
}

// For a page that was open when the new terms became required. With nothing typed, it goes to them; with something typed,
// it stays as it is, says so in the form, and stops reading by itself.
export function TermsWatch({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const { data: user, dataUpdatedAt } = useCurrentUser();
  const hasUnsavedText = useUnsavedText();
  const [notices, setNotices] = useState(0);
  const say = useCallback(() => {
    setNotices((count) => count + 1);
    return () => setNotices((count) => count - 1);
  }, []);
  // Segurança goes on saving.
  const outdated = Boolean(user?.workspace && user.pending_terms?.outdated) && !opensBeforeTerms(pathname);
  // The answer of a departure says what cannot be undone: the page where it came stays until the person goes to another.
  const isDeparting = useIsMutating({ mutationKey: startDepartureKey }) > 0;
  const [departureOn, setDepartureOn] = useState<string>();
  if (departureOn !== pathname && (isDeparting || departureOn)) setDepartureOn(isDeparting ? pathname : undefined);
  const leaveUntouched = useEffectEvent(() => {
    if (departureOn || document.querySelector("[data-dirty]") || hasUnsavedText()) return;
    openTerms();
  });
  useEffect(() => {
    if (outdated) leaveUntouched();
  }, [outdated, pathname, dataUpdatedAt]);
  useEffect(() => {
    if (!outdated) return;
    // PersonWatch still reads the person on coming back: that is how the acceptance of another tab is known.
    focusManager.setFocused(false);
    return () => focusManager.setFocused(undefined);
  }, [outdated]);
  return <TermsContext value={{ outdated, isSaid: notices > 0, say }}>{children}</TermsContext>;
}

function AcceptLink() {
  return (
    <Button asChild variant="outline" className="mt-2 h-11 text-foreground md:h-9">
      <a href={termsPath()} target="_blank" rel="noopener">
        Ver e aceitar{" "}
        <span className="sr-only">(abre em nova aba)</span>
      </a>
    </Button>
  );
}

// The answer to a save that the server refused. Nothing is sent again by itself: only the click does it.
export function TermsRefusal({ isQuestion = false }: { isQuestion?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  // Not from the context: the pages that open without an account are out of TermsWatch.
  const { data: user } = useCurrentUser();
  const outdated = Boolean(user?.pending_terms?.outdated);
  // The person is read again after the refusal: until then, nothing was accepted.
  const [seen, setSeen] = useState(outdated);
  if (outdated && !seen) setSeen(true);
  const accepted = seen && !outdated;
  useSaying(!accepted);
  useEffect(() => focusOnMount(ref.current), []);
  useLayoutEffect(() => {
    // The link that opened the other tab had the focus, and is gone.
    if (accepted) focusNext(null, ref.current);
  }, [accepted]);
  return (
    <div ref={ref} tabIndex={-1} data-terms-refusal data-slot={accepted ? undefined : "save-failure"}>
      {!accepted && (
        <FormAlert>
          <p>
            <strong className="font-semibold">{isQuestion ? "Sua pergunta não foi enviada." : "Nada foi salvo."}</strong> Os
            Termos de uso mudaram. Aceite a versão nova e {isQuestion ? "envie" : "salve"} de novo.
          </p>
          <AcceptLink />
        </FormAlert>
      )}
      <div role="status">
        {accepted && (
          <Alert role={undefined}>
            <Info aria-hidden />
            <AlertDescription className="text-foreground">
              <p>
                <strong className="font-semibold">Aceite registrado.</strong> Agora {isQuestion ? "envie" : "salve"} de novo.
              </p>
            </AlertDescription>
          </Alert>
        )}
      </div>
    </div>
  );
}

// Above the button of a form with something typed, when nobody tried to save yet.
export function TermsChanged({ dirty, purpose = "salvar" }: { dirty: boolean; purpose?: "salvar" | "perguntar" }) {
  const { outdated } = useContext(TermsContext);
  const shown = outdated && dirty;
  useSaying(shown);
  return (
    <div
      aria-live="polite"
      // The refusal may be out of the form, in the same sheet.
      className="empty:sr-only [form:has([data-terms-refusal])_&]:hidden [[role=dialog]:has([data-terms-refusal])_&]:hidden"
    >
      {shown && <Waiting purpose={purpose} />}
    </div>
  );
}

// On top of a page that stays, when no form on the screen says it: what holds it may be a field already saved, a form
// without the notice, or something typed in a page that is hidden.
export function TermsPageNotice() {
  const { outdated, isSaid } = useContext(TermsContext);
  const shown = outdated && !isSaid;
  return (
    // On a low screen it would cover the page: there it stays on top, without following. globals.css keeps the focus out of it.
    <div
      aria-live="polite"
      data-terms-notice
      className={
        shown
          ? "mb-4 bg-background [@media(min-height:600px)]:sticky [@media(min-height:600px)]:top-14 [@media(min-height:600px)]:z-30 lg:[@media(min-height:600px)]:top-0"
          : "sr-only"
      }
    >
      {shown && <Waiting purpose="continuar" />}
    </div>
  );
}

function Waiting({ purpose }: { purpose: "salvar" | "perguntar" | "continuar" }) {
  return (
    <Alert role={undefined}>
      <Info aria-hidden />
      <AlertDescription className="text-foreground">
        <p>
          <strong className="font-semibold">Os Termos de uso mudaram.</strong> Aceite a versão nova para {purpose}.
        </p>
        <AcceptLink />
      </AlertDescription>
    </Alert>
  );
}
