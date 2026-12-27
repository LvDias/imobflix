"use client";

import { useCallback, useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { AppShell } from "@/components/shared/app-shell";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { OfflineNotice } from "@/components/shared/offline-notice";
import { PageHeader } from "@/components/shared/page-header";
import { PageNotFound } from "@/components/shared/page-not-found";
import { SignOutButton } from "@/components/shared/sign-out";
import { openTerms } from "@/components/shared/use-new-terms-first";
import { useTabTitle } from "@/components/shared/use-tab-title";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { api, ApiError } from "@/lib/api/client";
import { watchSession } from "@/lib/api/send";
import { brandName } from "@/lib/brand";
import { replaceDocument, signOut } from "@/lib/session";
import { renewSession } from "../api/renew-session";
import { checksKey } from "../api/use-checks";
import { AreaContext, entryRefusals, type Answer, type Draft, type Entry } from "./area-context";
import { EntryForm } from "./entry-form";

const entryKey = ["platform-entry"];

const readEntry = (signal?: AbortSignal) => api.GET("/api/platform/entry", { signal });

export function PlatformArea({ children }: { children: React.ReactNode }) {
  const queryClient = useQueryClient();
  const [isGone, setIsGone] = useState(false);
  const [draft, setDraft] = useState<Draft>();
  const [landing, setLanding] = useState<{ next?: string; isDue: boolean }>({ isDue: false });
  const hasLeft = useEmptyWhenLeft();

  const ask = useCallback(
    async <Data,>(send: () => Promise<Answer<Data>>) => {
      let answer = await send();
      if (answer.response.status === 404) {
        // The access of the session may be over: the area answers the same 404 as to a stranger, before it reads or writes.
        await renewSession();
        answer = await send();
        if (answer.response.status === 404 && (await readEntry(AbortSignal.timeout(10_000))).response.status === 404) {
          setIsGone(true);
          setDraft(undefined);
        }
      }
      const code = answer.error?.error.code ?? "";
      if (answer.response.status === 403 && entryRefusals.includes(code)) {
        queryClient.setQueryData<Entry>(entryKey, { has_two_factor: code !== "two_factor_required", entered_until: null });
      }
      if (code === "terms_outdated") openTerms();
      if (!answer.response.ok) throw new ApiError(answer.response, answer.error);
      return answer.data as Data;
    },
    [queryClient],
  );

  const { data: entry, error, isFetching, refetch } = useQuery({
    queryKey: entryKey,
    networkMode: "always",
    queryFn: async ({ signal }) => (await ask(() => readEntry(signal))).data,
  });
  const enteredUntil = entry?.entered_until;
  const [wasEntered, setWasEntered] = useState(false);
  if (enteredUntil && !wasEntered) setWasEntered(true);

  useEffect(() => {
    if (!enteredUntil) return;
    const end = new Date(enteredUntil).getTime();
    let isAsking = false;
    let isOver = false;
    // The hour is compared, and not waited for: a timer does not count while the device sleeps.
    const check = async () => {
      if (isAsking || Date.now() < end) return;
      isAsking = true;
      // The clock of this device may be ahead: the API says whether it is over. No answer is the end.
      const answer = await ask(() => readEntry(AbortSignal.timeout(10_000))).catch(() => undefined);
      isAsking = false;
      if (isOver) return;
      queryClient.setQueryData<Entry>(entryKey, (last) => answer?.data ?? (last && { ...last, entered_until: null }));
    };
    const timer = setInterval(check, 30_000);
    document.addEventListener("visibilitychange", check);
    return () => {
      isOver = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [enteredUntil, ask, queryClient]);

  useEffect(() => {
    if (!enteredUntil || isGone) queryClient.removeQueries({ queryKey: checksKey });
  }, [enteredUntil, isGone, queryClient]);

  if (hasLeft) return null;
  if (isGone) return <Gone />;
  return (
    <AreaContext value={{ ask, draft, setDraft, landing, setLanding }}>
      <Header />
      <main id="conteudo" tabIndex={-1} className="mx-auto w-full max-w-4xl px-4 py-6 md:px-6">
        <OfflineNotice />
        {enteredUntil ? (
          children
        ) : entry ? (
          <EntryForm
            hasTwoFactor={entry.has_two_factor}
            hasEnded={wasEntered}
            onEntered={(entered) => queryClient.setQueryData<Entry>(entryKey, entered)}
            onDoubt={refetch}
          />
        ) : (
          <div className="space-y-6">
            <PageHeader title="Área da equipe" />
            {error ? (
              <ErrorState
                description="Não foi possível abrir a área da equipe."
                retrying={isFetching}
                onRetry={() => void refetch()}
              />
            ) : (
              <Delayed>
                <div aria-busy="true" className="max-w-md space-y-6">
                  <span className="sr-only">Carregando…</span>
                  <Skeleton className="h-16 w-full" />
                  <Skeleton className="h-16 w-full" />
                  <Skeleton className="h-11 w-full" />
                </div>
              </Delayed>
            )}
          </div>
        )}
      </main>
    </AreaContext>
  );
}

// The browser may keep the page it leaves as it is, to go back to it: it keeps it empty. And the session is of every tab: when
// another one signs out, or somebody else in, nothing read by the person before stays here.
function useEmptyWhenLeft() {
  const [hasLeft, setHasLeft] = useState(false);
  useEffect(() => {
    const leave = () => flushSync(() => setHasLeft(true));
    const reload = () => replaceDocument(window.location.pathname + window.location.search);
    const comeBack = ({ persisted }: PageTransitionEvent) => {
      if (persisted) reload();
    };
    const stopWatching = watchSession(() => {
      leave();
      reload();
    });
    window.addEventListener("pagehide", leave);
    window.addEventListener("pageshow", comeBack);
    return () => {
      stopWatching();
      window.removeEventListener("pagehide", leave);
      window.removeEventListener("pageshow", comeBack);
    };
  }, []);
  return hasLeft;
}

function Header() {
  return (
    <>
      <header className="flex min-h-14 flex-col gap-2 border-b px-4 py-2 md:flex-row md:items-center md:justify-between md:px-6">
        <p className="flex min-h-11 items-center text-base font-semibold">{brandName} · Área da equipe</p>
        <div className="grid grid-cols-2 gap-2 large-text:grid-cols-1 md:flex">
          <Button asChild variant="outline" className="h-11">
            {/* A new document, and not a page of Next, which would keep the area in memory. */}
            {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
            <a href="/">Voltar ao {brandName}</a>
          </Button>
          <SignOutButton onSignOut={signOut} />
        </div>
      </header>
      <p className="bg-muted px-4 py-2 text-sm md:px-6">
        Você vê dados de outras pessoas. Cada abertura de documento fica registrada com o seu nome.
      </p>
    </>
  );
}

// Somebody who left the team with the area open.
function Gone() {
  useTabTitle("Página não encontrada");
  return (
    <AppShell>
      <PageNotFound />
    </AppShell>
  );
}
