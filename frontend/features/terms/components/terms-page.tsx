"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { formatDay } from "@/components/shared/business-date";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { maybeDone, retryAdvice } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { SaveFailure } from "@/components/shared/save-failure";
import { BackLink } from "@/components/shared/settings-back-link";
import { SignOutButton } from "@/components/shared/sign-out";
import { SubmitButton } from "@/components/shared/submit-button";
import { SupportContact } from "@/components/shared/support-contact";
import { Skeleton } from "@/components/ui/skeleton";
import type { components } from "@/lib/api/schema";
import { legalVersions, type LegalVersion } from "@/lib/legal";
import { replaceDocument, returnPath, signOut, useCurrentUser } from "@/lib/session";
import { useAcceptTerms, useTermsAcceptances } from "../api/use-terms";

type PendingTerms = components["schemas"]["PendingTermsDto"];

const title = "Novos Termos e Política de privacidade";
const goBack = () => returnPath(window.location.search);

// From the version asked back to the last one accepted, without it. Empty when this page does not have the text asked.
function versionsSince(asked: string, accepted?: string) {
  const news = legalVersions.slice(0, -1);
  const first = news.findIndex(({ number }) => number === asked);
  const last = news.findIndex(({ number }) => number === accepted);
  return first === -1 ? [] : news.slice(first, last === -1 ? undefined : last);
}

// From other features. `conversations`: how to read and erase the own ones. `requests`: what customers asked for and waits
// for this person, also when the texts cannot be read, because it has a term. `leaving`: the agencies to leave without
// accepting.
export function TermsPage({
  conversations,
  leaving,
  requests,
}: {
  conversations?: React.ReactNode;
  leaving?: React.ReactNode;
  requests?: React.ReactNode;
}) {
  const { data: user } = useCurrentUser();
  const pending = user?.pending_terms;
  const notice = user?.terms_notice;
  const accepted = useTermsAcceptances(Boolean(pending));
  const nothingNew = Boolean(user && !pending && !notice);
  useEffect(() => {
    if (nothingNew) replaceDocument(goBack());
  }, [nothingNew]);

  const asked = pending ?? notice;
  if (!asked) return null;
  const versions = pending ? versionsSince(pending.version, accepted.data?.[0]?.version) : versionsSince(asked.version).slice(0, 1);
  const unread = Boolean(pending) && accepted.data === undefined;
  const failed = unread ? accepted.isError : versions.length === 0;
  return (
    <div className="space-y-6">
      <PageHeader
        title={title}
        description={
          pending?.outdated
            ? `Valem desde ${formatDay(asked.effective_on)}. Para continuar usando o Imobflix, leia e aceite.`
            : `Valem ${pending ? "a partir de" : "desde"} ${formatDay(asked.effective_on)}.`
        }
        before={!pending?.outdated && <BackLink href={goBack()}>Voltar</BackLink>}
      />
      {pending?.outdated && requests}
      {failed ? (
        <>
          <ErrorState
            title="Não foi possível carregar os textos."
            description={retryAdvice(accepted.error)}
            retrying={accepted.isFetching}
            // Without the text asked, this page is older than it: only a new one has it.
            onRetry={() => (unread ? void accepted.refetch() : window.location.reload())}
          />
          <SignOutButton onSignOut={signOut} />
        </>
      ) : unread ? (
        <Delayed>
          <div aria-busy="true" className="space-y-3">
            <span className="sr-only">Carregando os textos…</span>
            <Skeleton className="h-24 w-full" />
            <Skeleton className="h-11 w-full" />
          </div>
        </Delayed>
      ) : (
        <>
          <Changes versions={versions} />
          {pending && <AcceptForm terms={pending} />}
          {pending?.outdated && (
            <Refusal isOwner={pending.owns_an_account} leaving={leaving}>
              {conversations}
            </Refusal>
          )}
        </>
      )}
    </div>
  );
}

function Changes({ versions }: { versions: LegalVersion[] }) {
  return (
    <section className="space-y-3">
      <h2 className="text-base font-semibold">O que mudou</h2>
      {versions.map(({ number, effectiveOn, changes }) => (
        <div key={number} className="space-y-1">
          {versions.length > 1 && (
            <h3 className="text-sm font-semibold">
              Versão {number}, de {formatDay(effectiveOn)}
            </h3>
          )}
          <ul className="list-disc space-y-1 pl-5">
            {changes.map((change) => (
              <li key={change}>{change}</li>
            ))}
          </ul>
        </div>
      ))}
      <div className="flex flex-col md:flex-row md:gap-6">
        <TextLink href={`/termos/${versions[0].number}`}>Ler os Termos de uso</TextLink>
        <TextLink href={`/privacidade/${versions[0].number}`}>Ler a Política de privacidade</TextLink>
      </div>
    </section>
  );
}

function TextLink({ href, children }: { href: string; children: string }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className="inline-flex min-h-11 items-center self-start text-sm text-primary underline"
    >
      {children}{" "}
      <span className="sr-only">(abre em nova aba)</span>
    </a>
  );
}

function AcceptForm({ terms: { version } }: { terms: PendingTerms }) {
  const accept = useAcceptTerms();
  const boxRef = useRef<HTMLButtonElement>(null);
  // A tick holds only for the version it was given to: another one may come with the page open.
  const [seen, setSeen] = useState(version);
  const [marked, setMarked] = useState(false);
  const [missing, setMissing] = useState(false);
  const changed = seen !== version;
  const ticked = marked && !changed;
  useEffect(() => {
    if (changed) boxRef.current?.focus();
  }, [changed]);
  return (
    <form
      method="post"
      className="space-y-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (accept.isPending) return;
        if (!ticked) {
          setMissing(true);
          boxRef.current?.focus();
          return;
        }
        accept.mutate(version, { onSuccess: () => replaceDocument(goBack(), "Aceite registrado.") });
      }}
    >
      {changed ? (
        <FormAlert>Os textos mudaram de novo. Leia antes de aceitar.</FormAlert>
      ) : (
        accept.error && (
          <SaveFailure
            key={accept.submittedAt}
            error={accept.error}
            unconfirmed={maybeDone(accept.error, "o aceite foi registrado", "toque de novo em Aceitar e continuar")}
          />
        )
      )}
      <CheckboxRow
        ref={boxRef}
        checked={ticked}
        onCheckedChange={(checked) => {
          setMarked(checked === true);
          setSeen(version);
          setMissing(false);
          if (changed) accept.reset();
        }}
        label="Li e aceito os Termos de uso e a Política de privacidade."
        error={missing ? "Para continuar, aceite os termos." : undefined}
      />
      <SubmitButton pending={accept.isPending || accept.isSuccess} pendingLabel="Salvando…">
        Aceitar e continuar
      </SubmitButton>
    </form>
  );
}

function Refusal({
  isOwner,
  leaving,
  children,
}: {
  isOwner: boolean;
  leaving: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="space-y-3 border-t pt-6">
      <h2 className="text-base font-semibold">Se você não quiser aceitar</h2>
      <p className="text-sm">
        Suas contas ficam fechadas para você. Não aceitar não apaga nada.
        {isOwner && " Quem participa das suas contas continua usando."}
      </p>
      <p className="text-sm">Em Segurança, você cuida do seu acesso e baixa os seus dados.</p>
      {isOwner && (
        <p className="text-sm">
          Quer excluir a conta? <SupportContact />
        </p>
      )}
      {leaving}
      <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
        <div className="flex flex-col items-start md:flex-row md:gap-6">
          {children}
          <Link
            href="/configuracoes/seguranca"
            className="inline-flex min-h-11 items-center text-sm text-primary underline"
          >
            Abrir Segurança
          </Link>
        </div>
        <SignOutButton onSignOut={signOut} />
      </div>
    </section>
  );
}
