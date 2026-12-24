"use client";

import { createContext, useContext, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { usePathname } from "next/navigation";
import { focusManager } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { replaceDocument, termsPath, useCurrentUser } from "@/lib/session";
import { focusOnMount } from "./failure-text";
import { FormAlert } from "./form-alert";
import { opensBeforeTerms } from "./use-new-terms-first";
import { useUnsavedText } from "./use-unsaved-text";

const Outdated = createContext(false);

// For a page that was open when the new terms became required. With nothing typed, it goes to them; with something typed,
// it stays as it is, says so in the form, and stops reading by itself.
export function TermsWatch({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const { data: user, dataUpdatedAt } = useCurrentUser();
  const hasUnsavedText = useUnsavedText();
  const outdated = Boolean(user?.workspace && user.pending_terms?.outdated);
  const leaveUntouched = useEffectEvent(() => {
    if (opensBeforeTerms(pathname) || document.querySelector("[data-dirty]") || hasUnsavedText()) return;
    replaceDocument(termsPath(window.location.pathname + window.location.search));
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
  return <Outdated value={outdated}>{children}</Outdated>;
}

function AcceptLink() {
  return (
    <Button asChild variant="outline" className="mt-2 h-11 text-foreground md:h-9">
      <a href={termsPath()} target="_blank" rel="noopener">
        Ver e aceitar
        <span className="sr-only"> (abre em nova aba)</span>
      </a>
    </Button>
  );
}

// The answer to a save that the server refused. Nothing is sent again by itself: only the click does it.
export function TermsRefusal() {
  const ref = useRef<HTMLDivElement>(null);
  const outdated = useContext(Outdated);
  // The person is read again after the refusal: until then, nothing was accepted.
  const [seen, setSeen] = useState(outdated);
  if (outdated && !seen) setSeen(true);
  const accepted = seen && !outdated;
  useEffect(() => focusOnMount(ref.current), []);
  useLayoutEffect(() => {
    // The link that opened the other tab had the focus, and is gone.
    if (accepted && document.activeElement === document.body) ref.current?.focus();
  }, [accepted]);
  return (
    <div ref={ref} tabIndex={-1} data-terms-refusal>
      {!accepted && (
        <FormAlert>
          <p>
            <strong className="font-semibold">Nada foi salvo.</strong> Os Termos de uso mudaram. Aceite a versão nova e
            salve de novo.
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
                <strong className="font-semibold">Aceite registrado.</strong> Agora salve de novo.
              </p>
            </AlertDescription>
          </Alert>
        )}
      </div>
    </div>
  );
}

// Above the button of a form with something typed, when nobody tried to save yet.
export function TermsChanged({ dirty }: { dirty: boolean }) {
  const outdated = useContext(Outdated);
  return (
    <div aria-live="polite" className="empty:sr-only [form:has([data-terms-refusal])_&]:hidden">
      {outdated && dirty && (
        <Alert role={undefined}>
          <Info aria-hidden />
          <AlertDescription className="text-foreground">
            <p>
              <strong className="font-semibold">Os Termos de uso mudaram.</strong> Aceite a versão nova para salvar.
            </p>
            <AcceptLink />
          </AlertDescription>
        </Alert>
      )}
    </div>
  );
}
