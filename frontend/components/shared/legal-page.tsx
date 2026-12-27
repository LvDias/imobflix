"use client";

import Link from "next/link";
import { FileText } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Skeleton } from "@/components/ui/skeleton";
import { legalVersions, versionText, type LegalVersion } from "@/lib/legal";
import type { LegalDocument } from "@/lib/legal-texts";
import { formatDay } from "./business-date";
import { Delayed } from "./delayed";
import { ErrorState } from "./error-state";
import { legalPages } from "./legal-pages";
import { PageHeader } from "./page-header";
import { SupportAddress } from "./support-contact";
import { useTermsInForce } from "./use-terms-in-force";

// The API says which version is in force. With a single one there is nothing to ask.
export function LegalPage({ document, texts }: { document: LegalDocument; texts: Record<string, React.ReactNode> }) {
  const hasOthers = legalVersions.length > 1;
  const { data, isError, isFetching, refetch } = useTermsInForce(hasOthers);
  const number = hasOthers ? data : legalVersions[0].number;
  const index = legalVersions.findIndex((version) => version.number === number);
  const { title, href } = legalPages[document];
  const isUnknown = number !== undefined && index === -1;
  if (index === -1) {
    return (
      <>
        <PageHeader title={title} />
        {isUnknown || isError ? (
          <>
            <ErrorState
              title="Não foi possível saber qual versão vale hoje."
              description="Tente de novo ou leia uma das versões abaixo."
              retrying={isFetching}
              // This page is older than the version in force: only a new one has it.
              onRetry={() => (isUnknown ? window.location.reload() : void refetch())}
            />
            <Versions title="Versões" versions={legalVersions} href={href} />
          </>
        ) : (
          <Delayed>
            <div aria-busy="true" className="space-y-3">
              <span className="sr-only">Carregando o texto…</span>
              <Skeleton className="h-5 w-full" />
              <Skeleton className="h-5 w-full" />
              <Skeleton className="h-5 w-2/3" />
            </div>
          </Delayed>
        )}
        <LegalFooter document={document} />
      </>
    );
  }
  const inForce = legalVersions[index];
  const coming = legalVersions.slice(0, index).reverse();
  return (
    <>
      <PageHeader title={title} description={versionText(inForce)} />
      {coming.length > 0 && (
        <Alert role={undefined}>
          <FileText aria-hidden />
          <AlertDescription className="text-foreground">
            {coming.map(({ number, effectiveOn }) => (
              <div key={number}>
                <p>
                  A versão {number} vale a partir de {formatDay(effectiveOn)}.
                </p>
                <LegalLink href={`${href}/${number}`}>Ler a versão {number}</LegalLink>
              </div>
            ))}
          </AlertDescription>
        </Alert>
      )}
      {texts[inForce.number]}
      <Versions title="Versões anteriores" versions={legalVersions.slice(index + 1)} href={href} />
      <LegalFooter document={document} />
    </>
  );
}

function Versions({ title, versions, href }: { title: string; versions: LegalVersion[]; href: string }) {
  if (versions.length === 0) return null;
  return (
    <section className="space-y-2">
      <h2 className="text-lg font-semibold">{title}</h2>
      <ul>
        {versions.map((version) => (
          <li key={version.number}>
            <LegalLink href={`${href}/${version.number}`}>{versionText(version).slice(0, -1)}</LegalLink>
          </li>
        ))}
      </ul>
    </section>
  );
}

// With `number`, the other text is the one of the same version.
export function LegalFooter({
  document,
  number,
  children,
}: {
  document: LegalDocument;
  number?: string;
  children?: React.ReactNode;
}) {
  const other = legalPages[document === "terms" ? "privacy" : "terms"];
  return (
    <div className="space-y-2 border-t pt-6">
      {children}
      <p>
        Leia também:{" "}
        <Link href={number ? `${other.href}/${number}` : other.href} className="text-primary underline">
          {other.title}
        </Link>
      </p>
      <p>
        <a href="/licencas.txt" className="text-primary underline">
          Licenças de terceiros
        </a>
      </p>
      <p>
        Dúvidas? <SupportAddress />
      </p>
    </div>
  );
}

export function LegalLink({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <Link href={href} className="inline-flex min-h-11 items-center text-primary underline">
      <span>{children}</span>
    </Link>
  );
}
