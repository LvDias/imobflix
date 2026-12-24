"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { legalVersion, newTermsVersions } from "@/lib/legal";
import { termsPath, useCurrentUser } from "@/lib/session";
import { useTermsAcceptances } from "../api/use-terms";

const linkClass = "inline-flex min-h-11 items-center self-start text-sm text-primary underline md:min-h-0";

// Only from the first new version on: until then there is a single one, and everybody accepted it to sign up.
export function TermsCard() {
  const { data: user } = useCurrentUser();
  const pending = user?.pending_terms;
  const isShown = Boolean(pending) || newTermsVersions.length > 0;
  const { data: acceptances, isError, isFetching, refetch } = useTermsAcceptances(isShown);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [open, setOpen] = useState(false);
  if (!isShown) return null;
  const last = acceptances?.[0];
  return (
    <Card className="gap-2 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Termos e privacidade
      </h2>
      {pending && (
        <>
          <p className="text-sm">Uma versão nova espera o seu aceite.</p>
          <Link href={termsPath("/configuracoes/seguranca")} className={linkClass}>
            Ver o que mudou
          </Link>
        </>
      )}
      {last && (
        <>
          <p className="text-sm text-muted-foreground">
            Você aceitou a versão {last.version} em {formatDateTime(last.accepted_at).split(" ")[0]}.
          </p>
          <FormSheet
            trigger={
              <button type="button" className={linkClass}>
                Ver meus aceites
              </button>
            }
            title="Meus aceites"
            readOnly
            open={open}
            onOpenChange={setOpen}
          >
            <ul className="divide-y">
              {acceptances.map(({ version, accepted_at }) => (
                <li key={version} className="space-y-1 py-3 text-sm">
                  <p className="font-semibold">Versão {version}</p>
                  <p className="text-muted-foreground">Aceita em {formatDateTime(accepted_at)}</p>
                  {/* shortcut: only the text in force has a page, link the others when "Versões anteriores" exists. */}
                  {version === legalVersion.number && (
                    <p className="flex flex-wrap gap-x-4">
                      <TextLink href="/termos">Termos de uso</TextLink>
                      <TextLink href="/privacidade">Política de privacidade</TextLink>
                    </p>
                  )}
                </li>
              ))}
            </ul>
          </FormSheet>
        </>
      )}
      {!acceptances && isError && (
        <ErrorState
          description="Não foi possível carregar os seus aceites."
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        />
      )}
      {!acceptances && !isError && (
        <Delayed>
          <div aria-busy="true">
            <span className="sr-only">Carregando os seus aceites…</span>
            <Skeleton className="h-11 w-full" />
          </div>
        </Delayed>
      )}
    </Card>
  );
}

function TextLink({ href, children }: { href: string; children: string }) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer" className={linkClass}>
      {children}
      <span className="sr-only"> (abre em nova aba)</span>
    </a>
  );
}
