"use client";

import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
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
  const isShown = address !== undefined;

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
    const timer = setTimeout(() => hide(), shownFor);
    return () => clearTimeout(timer);
  }, [isShown]);

  return (
    <div className="space-y-3">
      {address ? (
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
        {wasHidden && !isShown && "O endereço foi escondido. Abra de novo se precisar."}
      </p>
    </div>
  );
}
