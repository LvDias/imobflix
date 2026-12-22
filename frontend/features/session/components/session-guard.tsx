"use client";

import { useEffect } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { replaceDocument, signInPath, useCurrentUser } from "@/lib/session";
import { useAccountEntry } from "../api/use-account-entry";

export function SessionGuard({ children }: { children: React.ReactNode }) {
  const { data: user, error, refetch } = useCurrentUser();
  const entry = useAccountEntry(Boolean(user && !user.workspace));
  const signedOut = error instanceof ApiError && error.status === 401;
  const sessionEnded = signedOut && Boolean(user);

  useEffect(() => {
    if (!signedOut) return;
    const returnTo = window.location.pathname + window.location.search;
    replaceDocument(signInPath({ notice: sessionEnded ? "sessao-encerrada" : undefined, returnTo }));
  }, [signedOut, sessionEnded]);

  const entryPath = user && !user.workspace && !signedOut ? entry.data : undefined;
  useEffect(() => {
    if (entryPath) replaceDocument(entryPath);
  }, [entryPath]);

  if (user?.workspace && !signedOut) return children;
  if (!signedOut && (user ? entry.error : error)) {
    return (
      <div className="space-y-6">
        <PageHeader title="Algo deu errado" />
        <ErrorState
          description="Verifique sua conexão e tente novamente."
          onRetry={() => void (user ? entry.refetch() : refetch())}
        />
      </div>
    );
  }
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-8 w-48" />
        <Skeleton className="h-40 w-full" />
      </div>
    </Delayed>
  );
}
