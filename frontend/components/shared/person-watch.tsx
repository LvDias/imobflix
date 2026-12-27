"use client";

import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { checkPage, leavePage, watchPage } from "@/lib/api/send";
import { openChannel } from "@/lib/open-channel";
import { currentUserKey, keepLostAccount, replaceDocument, signInPath } from "@/lib/session";
import { freezePage } from "./freeze-page";
import { memberIsGone } from "./member-is-gone";
import { lossOf, typedSheets } from "./text-loss";
import { useUnsavedText } from "./use-unsaved-text";

type Leaving = Parameters<Parameters<typeof watchPage>[0]["leave"]>[0];
type Frozen = ReturnType<typeof freezePage>;

const pageAddress = () => window.location.pathname + window.location.search;

// Without what opens an empty sheet by itself: the one that was open is gone, and what was typed is told in a notice.
function addressWithoutSheet() {
  const { pathname, searchParams } = new URL(window.location.href);
  searchParams.delete("novo");
  return pathname + (searchParams.size > 0 ? `?${searchParams}` : "");
}

function openDocument({ path = "/", notice, signedOut, lostAccount }: Leaving) {
  if (signedOut) {
    const signIn = signInPath({ notice: "sessao-encerrada", returnTo: pageAddress() });
    return notice ? replaceDocument(signIn, notice) : replaceDocument(signIn);
  }
  if (!lostAccount?.name) return notice ? replaceDocument(path, notice) : replaceDocument(path);
  if (!lostAccount.choosing) {
    return replaceDocument(path, { warning: `Você não tem mais acesso à conta ${lostAccount.name}.` });
  }
  keepLostAccount(lostAccount.personId, lostAccount.name);
  replaceDocument(path);
}

export function PersonWatch({ children }: { children: React.ReactNode }) {
  const queryClient = useQueryClient();
  const [leaving, setLeaving] = useState<Leaving>();
  const [frozen, setFrozen] = useState<Frozen & { accountName?: string }>();
  const stopped = useRef(false);
  // The still copy has other fields, which nobody typed in.
  const lossAtStop = useRef<string>(undefined);
  const erasedAt = useRef(-Infinity);
  const hasUnsavedText = useUnsavedText();
  // While what was typed is still on the screen. What was being sent counts: the API refused it.
  const typedLoss = useEffectEvent(() => {
    const typed = new Set<Element>(typedSheets(undefined, { orSending: true }));
    hasUnsavedText({ onlyTyped: true, into: typed });
    return lossOf([...typed]);
  });
  const lossNow = useEffectEvent(() => (stopped.current ? lossAtStop.current : typedLoss()));
  const ofSignedOut = useEffectEvent((next: Leaving): Leaving => {
    const loss = lossNow();
    return { ...next, notice: loss ? { warning: loss } : undefined };
  });
  const withLoss = useEffectEvent(({ path = addressWithoutSheet(), notice }: Leaving): Leaving => {
    const said = typeof notice === "object" ? notice.warning : undefined;
    const loss = lossNow();
    const warning = [said, loss].filter(Boolean).join(" ");
    return { path, notice: warning ? { warning } : undefined };
  });

  useEffect(
    () =>
      watchPage({
        leave: (next) => {
          const leaving = next.saysLoss ? withLoss(next) : next.signedOut ? ofSignedOut(next) : next;
          setLeaving((current) => current ?? leaving);
        },
        stop: (accountName) => {
          lossAtStop.current = typedLoss();
          stopped.current = true;
          // The screen may still show the customer: the live page takes a moment to forget one.
          if (performance.now() - erasedAt.current < 1_000) return leavePage();
          setFrozen({ ...freezePage(), accountName });
        },
        recheck: () => void queryClient.invalidateQueries({ queryKey: currentUserKey }),
      }),
    [queryClient],
  );

  // From the start: ErasureWatch goes away with the live page, and the copy may show the customer that was just erased.
  useEffect(() => {
    const onErased = () => {
      erasedAt.current = performance.now();
      if (stopped.current) leavePage();
    };
    const erasures = openChannel("customer-erasure");
    if (erasures) erasures.onmessage = onErased;
    window.addEventListener(memberIsGone, onErased);
    return () => {
      erasures?.close();
      window.removeEventListener(memberIsGone, onErased);
    };
  }, []);

  useEffect(() => {
    let waiting: ReturnType<typeof setTimeout> | undefined;
    const check = async () => {
      waiting = undefined;
      if (stopped.current) return void checkPage();
      // A read already on its way may carry the account from before the person came back.
      await queryClient.cancelQueries({ queryKey: currentUserKey });
      await queryClient.refetchQueries({ queryKey: currentUserKey, type: "active" });
    };
    // One return fires up to three events: a single read, which starts after them.
    const comeBack = () => {
      if (document.visibilityState !== "hidden") waiting ??= setTimeout(() => void check(), 50);
    };
    window.addEventListener("focus", comeBack);
    window.addEventListener("pageshow", comeBack);
    document.addEventListener("visibilitychange", comeBack);
    return () => {
      clearTimeout(waiting);
      window.removeEventListener("focus", comeBack);
      window.removeEventListener("pageshow", comeBack);
      document.removeEventListener("visibilitychange", comeBack);
    };
  }, [queryClient]);

  useEffect(() => {
    if (leaving) openDocument(leaving);
  }, [leaving]);

  if (leaving) return null;
  return frozen ? <FrozenPage frozen={frozen} /> : children;
}

function FrozenPage({ frozen }: { frozen: Frozen & { accountName?: string } }) {
  const queryClient = useQueryClient();
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    ref.current?.replaceChildren(...frozen.copies);
    frozen.restore();
    void queryClient.cancelQueries();
    queryClient.clear();
  }, [frozen, queryClient]);
  return (
    <>
      <div ref={ref} data-account-changed className="**:animate-none!" onSubmit={(event) => event.preventDefault()} />
      <div
        role="alert"
        className="fixed inset-x-0 bottom-0 z-[60] max-h-[50dvh] overflow-y-auto border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] text-foreground shadow-lg"
      >
        <div className="mx-auto flex max-w-3xl flex-col gap-3 md:flex-row md:items-center md:justify-between">
          <p className="text-sm wrap-anywhere">
            A conta ativa mudou em outra aba. Esta página é da conta {frozen.accountName ?? "anterior"} e não salva
            mais nada. Se você acabou de salvar, confira nessa conta antes de digitar de novo. Copie o que precisar e recarregue.
          </p>
          <Button className="h-11 md:h-9" onClick={() => leavePage()}>
            Recarregar
          </Button>
        </div>
      </div>
    </>
  );
}
