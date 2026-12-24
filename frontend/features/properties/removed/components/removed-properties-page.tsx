"use client";

import { cn } from "cn";
import { ArrowLeft, Building2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useBackToList } from "@/components/shared/back-to-list";
import { formatDay, localDateTime } from "@/components/shared/dates";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { useLandingAfterRow } from "@/components/shared/focus-next";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { removedPerPage, useRemovedProperties, useRestore, type RemovedProperty } from "../../shared/api/use-removed";
import { formatPlace } from "../../shared/format";

const headingRef = {
  get current() {
    return shownTitle();
  },
};
const focusTitle = () => headingRef.current?.focus();

export function RemovedPropertiesPage() {
  const [pagina, setPagina] = useQueryState("pagina", parseAsInteger.withDefault(1));
  const back = useBackToList("/imoveis");
  const page = Math.max(1, pagina);
  const query = useRemovedProperties(page);
  const total = query.data?.meta.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / removedPerPage));
  const properties = query.data?.data ?? [];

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
        title="Imóveis removidos"
        description="Eles saíram da lista, mas continuam guardados."
        before={
          <Link
            href="/imoveis"
            onClick={back.onClick}
            className="inline-flex h-11 items-center gap-1 rounded-md text-sm text-primary underline md:h-auto"
          >
            <ArrowLeft className="size-4" aria-hidden />
            Imóveis
          </Link>
        }
      />
      {(query.isPending || (total > 0 && properties.length === 0)) && <LoadingRows rows={6} />}
      {query.isLoadingError && (
        <ErrorState
          description="Não foi possível carregar os imóveis removidos."
          retrying={query.isFetching}
          onRetry={retry}
        />
      )}
      {query.isRefetchError && (
        <LoadFailure retrying={query.isFetching} onRetry={retry}>
          Não foi possível atualizar os imóveis removidos.
        </LoadFailure>
      )}
      {query.data && total === 0 && (
        <EmptyState
          icon={Building2}
          title="Nenhum imóvel removido"
          description="Se você remover um imóvel, ele aparece aqui."
        />
      )}
      {properties.length > 0 && (
        <div
          aria-busy={query.isPlaceholderData}
          className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
        >
          <Card className="px-4 py-0">
            <ul className="divide-y">
              {properties.map((property) => (
                <RemovedRow key={property.id} property={property} />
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

function RemovedRow({ property }: { property: RemovedProperty }) {
  const { city, code, district, id, removed_at, removed_by, title } = property;
  const rowRef = useRef<HTMLLIElement>(null);
  const router = useRouter();
  const restore = useRestore();
  const [restoring, setRestoring] = useState(false);
  useLandingAfterRow(rowRef, headingRef);

  async function bringBack() {
    setRestoring(true);
    try {
      await restore(id);
      toast.success("Imóvel restaurado.", {
        action: { label: "Abrir", onClick: () => router.push(`/imoveis/${id}`) },
      });
    } catch (error) {
      if (error instanceof Error) toast.error(failureText(error));
    } finally {
      setRestoring(false);
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-col gap-3 py-4 md:flex-row md:items-center md:justify-between">
      <div className="min-w-0 space-y-1 text-sm">
        <p className="font-semibold wrap-anywhere">{title}</p>
        <p className="wrap-anywhere">
          <span className="tabular-nums">{code}</span> · {formatPlace({ district, city })}
        </p>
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
        {restoring ? "Restaurando…" : "Restaurar"} <span className="sr-only">{code}</span>
      </Button>
    </li>
  );
}
