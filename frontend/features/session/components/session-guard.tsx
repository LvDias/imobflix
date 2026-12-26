"use client";

import { usePathname } from "next/navigation";
import { useEffect } from "react";
import { newAccountsFor } from "@/components/shared/account-kind";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { PageHeader } from "@/components/shared/page-header";
import { opensBeforeTerms, useNewTermsFirst } from "@/components/shared/use-new-terms-first";
import { Skeleton } from "@/components/ui/skeleton";
import { ApiError } from "@/lib/api/client";
import { AccountChoice } from "./account-choice";
import { AccountLink } from "./account-link";
import { SuspendedAccount } from "./suspended-account";
import { replaceDocument, signInPath, useAccountEntry, useCurrentUser } from "@/lib/session";

// The only pages for who signed in and has no active account: they ask the API for the person alone.
const opensWithoutAccount = /^\/(configuracoes\/seguranca|novos-termos)(\/|$)/;

export function SessionGuard({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const open = opensWithoutAccount.test(pathname);
  const { data: user, error, refetch } = useCurrentUser();
  const termsFirst = useNewTermsFirst(!opensBeforeTerms(pathname));
  const accounts = user?.workspaces ?? [];
  const choosing = Boolean(user && !user.workspace) && accounts.length > 0;
  const entry = useAccountEntry(Boolean(user && !user.workspace) && !choosing && !open && !termsFirst);
  const signedOut = error instanceof ApiError && error.status === 401;
  const sessionEnded = signedOut && Boolean(user);

  useEffect(() => {
    if (!signedOut) return;
    const returnTo = window.location.pathname + window.location.search;
    replaceDocument(signInPath({ notice: sessionEnded ? "sessao-encerrada" : undefined, returnTo }));
  }, [signedOut, sessionEnded]);

  const entryPath = user && !user.workspace && !choosing && !open && !termsFirst && !signedOut ? entry.data : undefined;
  useEffect(() => {
    if (entryPath) replaceDocument(entryPath);
  }, [entryPath]);

  // One place for both: accepting the terms in another tab brings the account, and what was typed here has to stay.
  if (user && !signedOut && (user.workspace || (open && !termsFirst))) {
    return (
      <>
        {children}
        {user.workspace && <AccountLink accounts={accounts} activeId={user.workspace.id} />}
      </>
    );
  }
  if (user?.suspended && !signedOut) {
    return (
      <SuspendedAccount
        account={user.suspended}
        accounts={accounts}
        createsIndividual={newAccountsFor(user).includes("individual")}
      />
    );
  }
  if (user && choosing && !signedOut) return <AccountChoice personId={user.id} accounts={accounts} />;
  if (!signedOut && (user ? entry.error : error)) {
    return (
      <div className="space-y-6">
        <PageHeader title="Algo deu errado" />
        <ErrorState
          description={retryAdvice(user ? entry.error : error)}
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
