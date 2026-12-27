"use client";

import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { CopyButton } from "@/components/shared/copy-button";
import { FieldProblem } from "@/components/shared/field-problem";
import { revealFailure } from "@/components/shared/sensitive-field";
import { Button } from "@/components/ui/button";
import { FullAddress } from "../../shared/components/full-address";
import { addressLines } from "../../shared/text";
import { useReleasedAddress } from "../api/use-offer";

const shownFor = 5 * 60_000;

// The address is only here, while it is open: not in a query, in the address of the page nor in its title.
export function ReleasedAddress({ requestId, onRefused }: { requestId: string; onRefused: () => Promise<unknown> }) {
  const { data: address, error, isPending, mutate, reset } = useReleasedAddress(requestId, onRefused);
  const [wasHidden, setWasHidden] = useState(false);
  const boxRef = useRef<HTMLDivElement>(null);
  const addressRef = useRef<HTMLElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const hadFocus = useRef(false);
  const isShown = address !== undefined && !wasHidden;

  // Also when Next hides the page.
  useLayoutEffect(() => reset, [reset]);

  const hide = useEffectEvent(() => {
    hadFocus.current = boxRef.current?.contains(document.activeElement) ?? false;
    setWasHidden(true);
    reset();
  });
  useEffect(() => {
    if (!isShown) {
      if (hadFocus.current) buttonRef.current?.focus();
      hadFocus.current = false;
      return;
    }
    addressRef.current?.focus();
    const end = Date.now() + shownFor;
    // At once, before the browser stops the page: kept for "Voltar", it would come back with the address drawn.
    const hideNow = () => flushSync(() => hide());
    // A timer stops while the phone sleeps.
    const hideWhenOver = () => {
      if (Date.now() >= end) hideNow();
    };
    const timer = setTimeout(() => hide(), shownFor);
    window.addEventListener("pagehide", hideNow);
    window.addEventListener("pageshow", hideWhenOver);
    document.addEventListener("visibilitychange", hideWhenOver);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pagehide", hideNow);
      window.removeEventListener("pageshow", hideWhenOver);
      document.removeEventListener("visibilitychange", hideWhenOver);
    };
  }, [isShown]);

  return (
    <div className="space-y-3">
      {isShown ? (
        <div ref={boxRef} className="space-y-3">
          <FullAddress ref={addressRef} address={address} />
          <CopyButton text={addressLines(address).join("\n")}>Copiar endereço</CopyButton>
          <p className="text-sm text-muted-foreground">Não repasse. Quem captou vê o dia em que você abriu.</p>
        </div>
      ) : (
        <Button
          ref={buttonRef}
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isPending}
          onClick={() => {
            if (isPending) return;
            setWasHidden(false);
            mutate();
          }}
        >
          {isPending ? "Abrindo…" : "Ver endereço"}
        </Button>
      )}
      {error && <FieldProblem>{revealFailure(error)}</FieldProblem>}
      <p role="status" className="text-sm empty:sr-only">
        {wasHidden && "O endereço foi escondido. Abra de novo se precisar."}
      </p>
    </div>
  );
}
