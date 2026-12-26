"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { cn } from "cn";
import { Building2 } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { BackLink } from "@/components/shared/back-link";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { useLandingAfterRow } from "@/components/shared/focus-next";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { removedPerPage } from "../../shared/api/use-removed";

const headingRef = {
  get current() {
    return shownTitle();
  },
};
const focusTitle = () => headingRef.current?.focus();

type Texts = {
  title: string;
  back: { href: string; label: string };
  // "os imóveis removidos"
  what: string;
  empty: { title: string; description: string };
  restored: string;
  // "o imóvel"
  one: string;
};
type RemovedRecord = {
  id: string;
  title: string;
  details: React.ReactNode;
  // What tells this row from the others in the name of the button.
  shortName: string;
  removed_at: string;
  removed_by?: { name: string } | null;
};

export function RemovedPage<Row>({
  texts,
  useRemoved,
  toRecord,
  restore,
}: {
  texts: Texts;
  useRemoved: (page: number) => UseQueryResult<{ data: Row[]; meta: { total: number } }>;
  toRecord: (row: Row) => RemovedRecord;
  restore: (id: string) => Promise<unknown>;
}) {
  const [pagina, setPagina] = useQueryState("pagina", parseAsInteger.withDefault(1));
  const page = Math.max(1, pagina);
  const query = useRemoved(page);
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / removedPerPage));
  const records = (query.data?.data ?? []).map(toRecord);

  // Restoring the only one of the last page leaves that page without rows.
  const beyondEnd = Boolean(query.data) && !query.isPlaceholderData && page > totalPages;

  useEffect(() => {
    if (beyondEnd) void setPagina(totalPages === 1 ? null : totalPages, { history: "replace" });
  }, [beyondEnd, setPagina, totalPages]);

  function goTo(next: number) {
    void setPagina(next === 1 ? null : next, { history: "push" });
    focusTitle();
  }
  function retry() {
    focusTitle();
    void query.refetch();
  }

  return (
    <div className="space-y-6">
      <PageHeader
        title={texts.title}
        description="Eles saíram da lista, mas continuam guardados."
        before={<BackLink href={texts.back.href}>{texts.back.label}</BackLink>}
      />
      {(query.isPending || (total > 0 && records.length === 0)) && <LoadingRows rows={6} />}
      {query.isLoadingError && (
        <ErrorState
          description={`Não foi possível carregar ${texts.what}.`}
          retrying={query.isFetching}
          onRetry={retry}
        />
      )}
      {query.isRefetchError && (
        <LoadFailure retrying={query.isFetching} onRetry={retry}>
          {`Não foi possível atualizar ${texts.what}.`}
        </LoadFailure>
      )}
      {query.data && total === 0 && (
        <EmptyState
          icon={Building2}
          {...texts.empty}
        />
      )}
      {records.length > 0 && (
        <div
          aria-busy={query.isPlaceholderData}
          className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
        >
          <Card className="px-4 py-0">
            <ul className="divide-y">
              {records.map((record) => (
                <RemovedRow key={record.id} record={record} restore={restore} texts={texts} />
              ))}
            </ul>
          </Card>
          {total > removedPerPage && (
            <Pagination page={page} totalPages={totalPages} total={total} onPageChange={goTo} />
          )}
        </div>
      )}
    </div>
  );
}

function RemovedRow({
  record: { details, id, removed_at, removed_by, shortName, title },
  restore,
  texts: { back, one, restored },
}: {
  record: RemovedRecord;
  restore: (id: string) => Promise<unknown>;
  texts: Texts;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  const router = useRouter();
  const [restoring, setRestoring] = useState(false);
  useLandingAfterRow(rowRef, headingRef);

  async function bringBack() {
    setRestoring(true);
    try {
      await restore(id);
      dropDoubt(id);
      toast.success(restored, {
        action: { label: "Abrir", onClick: () => router.push(`${back.href}/${id}`) },
      });
    } catch (error) {
      // Also when it left the list: somebody else may have restored it.
      if (saidDoubt(error, id, `${one} foi restaurado`, `confira em ${back.label} antes de repetir`)) return;
      if (error instanceof Error) toast.error(failureText(error));
    } finally {
      setRestoring(false);
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-col gap-3 py-4 md:flex-row md:items-center md:justify-between">
      <div className="min-w-0 space-y-1 text-sm">
        <p className="font-semibold wrap-anywhere">{title}</p>
        <p className="wrap-anywhere">{details}</p>
        <p className="text-muted-foreground wrap-anywhere">
          Removido em <time dateTime={removed_at}>{formatDay(localDateTime(removed_at).date)}</time> por{" "}
          {removed_by?.name ?? "pessoa que saiu da conta"}
        </p>
      </div>
      <Button
        variant="outline"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-disabled={restoring}
        onClick={() => {
          if (!restoring) void bringBack();
        }}
      >
        {restoring ? "Restaurando…" : "Restaurar"} <span className="sr-only">{shortName}</span>
      </Button>
    </li>
  );
}
