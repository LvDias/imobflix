"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { useQueryState } from "nuqs";
import { ScrollText } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { ApiError } from "@/lib/api/client";
import { auditPerPage, useAuditRecords } from "../api/use-audit-records";
import { AuditList } from "./audit-list";

type AuditData = NonNullable<ReturnType<typeof useAuditRecords>["data"]>;

export function AuditPage() {
  const [rawPage, setRawPage] = useQueryState("pagina", { history: "push" });
  const pageValid = rawPage === null || /^[1-9]\d*$/.test(rawPage);
  const page = pageValid && rawPage ? Number(rawPage) : 1;

  useEffect(() => {
    if (!pageValid) void setRawPage(null, { history: "replace" });
  }, [pageValid, setRawPage]);

  const query = useAuditRecords(page);
  const [lastData, setLastData] = useState<AuditData>();
  if (query.data && query.data !== lastData) setLastData(query.data);
  const refused = isRefused(query.error);
  const data = refused ? undefined : (query.data ?? (query.isError ? lastData : undefined));

  const headingRef = useRef<HTMLHeadingElement>(null);
  const goTo = (next: number) => {
    void setRawPage(String(next));
    headingRef.current?.focus();
  };

  const retry = () => {
    void query.refetch();
    headingRef.current?.focus();
  };

  const totalPages = data ? Math.max(1, Math.ceil(data.meta.total / auditPerPage)) : 1;

  return (
    <div className="space-y-6">
      <PageHeader
        title="Auditoria"
        description="Histórico de alterações feitas na conta, por quem e por qual canal."
        before={<SettingsBackLink />}
      />
      {!refused && (
        <p className="text-sm">
          Entradas, trocas de senha e mudanças no perfil não entram nesta lista: cada pessoa vê só as suas. Registros
          antigos desse tipo continuam aqui.{" "}
          <Link href="/configuracoes/seguranca/atividade" className="text-primary underline">
            Ver a sua atividade
          </Link>
        </p>
      )}
      <section className="space-y-4">
        <h2 ref={headingRef} tabIndex={-1} className="sr-only">
          Registros
        </h2>
        {query.isError && <QueryError error={query.error} retrying={query.isFetching} onRetry={retry} />}
        {!data && query.isPending && <AuditSkeleton />}
        {data && data.data.length === 0 && data.meta.total === 0 && (
          <EmptyState
            icon={ScrollText}
            title="Nenhum registro ainda"
            description="As alterações feitas na conta aparecerão aqui."
          />
        )}
        {data && data.data.length === 0 && data.meta.total > 0 && (
          <EmptyState
            icon={ScrollText}
            title="Esta página não existe"
            description="A lista tem menos páginas do que o endereço pede."
            action={
              <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
                Ir para a primeira página
              </Button>
            }
          />
        )}
        {data && data.data.length > 0 && (
          <>
            <AuditList records={data.data} caption={`Registros de auditoria, página ${page} de ${totalPages}`} />
            {data.meta.total > auditPerPage && (
              <Pagination page={page} totalPages={totalPages} total={data.meta.total} onPageChange={goTo} />
            )}
          </>
        )}
      </section>
    </div>
  );
}

function isRefused(error: Error | null) {
  return error instanceof ApiError && (error.status === 401 || error.status === 403);
}

function QueryError({ error, retrying, onRetry }: { error: Error; retrying: boolean; onRetry: () => void }) {
  if (isRefused(error)) {
    return (
      <ErrorState
        title="Acesso não permitido"
        description="Você não tem permissão para ver a auditoria desta conta."
      />
    );
  }
  return <ErrorState description={retryAdvice(error)} onRetry={onRetry} retrying={retrying} />;
}

function AuditSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true">
        <span className="sr-only">Carregando registros…</span>
        <div className="hidden space-y-2 md:block">
          {Array.from({ length: 10 }, (_, i) => (
            <Skeleton key={i} className="h-10 w-full" />
          ))}
        </div>
        <div className="space-y-3 md:hidden">
          {Array.from({ length: 5 }, (_, i) => (
            <Skeleton key={i} className="h-32 w-full" />
          ))}
        </div>
      </div>
    </Delayed>
  );
}
