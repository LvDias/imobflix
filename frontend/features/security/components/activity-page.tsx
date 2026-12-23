"use client";

import Link from "next/link";
import { useQueryState } from "nuqs";
import { useEffect, useRef, useState } from "react";
import { ShieldCheck } from "lucide-react";
import { cn } from "cn";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { BackLink } from "@/components/shared/settings-back-link";
import { SupportContact } from "@/components/shared/support-contact";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { eventsPerPage, useSecurityEvents, type SecurityEvent } from "../api/use-security-events";
import { eventTexts, otherEvent } from "./event-texts";

export function ActivityPage() {
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title="Atividade de segurança"
        description="O que aconteceu com seu acesso e seus dados pessoais. Só você vê esta página."
        before={<BackLink href="/configuracoes/seguranca">Segurança</BackLink>}
      />
      <WhatToDo />
      <Activities />
      <p className="text-sm text-muted-foreground">O que aconteceu antes de este registro existir não aparece aqui.</p>
    </div>
  );
}

const actionClass = "inline-flex min-h-11 items-center text-primary underline md:min-h-0";

function WhatToDo() {
  return (
    <Card className="gap-3 p-4">
      <h2 className="text-base font-semibold">Não reconhece alguma atividade?</h2>
      <ol className="list-decimal space-y-3 pl-5 text-sm">
        <li>
          <p>Altere sua senha. As outras sessões serão encerradas.</p>
          <Link href="/configuracoes/seguranca#senha" className={actionClass}>
            Alterar senha
          </Link>
        </li>
        <li>
          <p>Confira se o e-mail, o celular e a verificação em duas etapas estão como você deixou.</p>
          <Link href="/configuracoes/seguranca" className={actionClass}>
            Conferir dados de acesso
          </Link>
        </li>
        <li>
          Algo continua errado? <SupportContact />
        </li>
      </ol>
    </Card>
  );
}

type Events = NonNullable<ReturnType<typeof useSecurityEvents>["data"]>;

function Activities() {
  const [rawPage, setRawPage] = useQueryState("pagina", { history: "push" });
  const pageValid = rawPage === null || /^[1-9]\d{0,5}$/.test(rawPage);
  const page = pageValid && rawPage ? Number(rawPage) : 1;
  useEffect(() => {
    if (!pageValid) void setRawPage(null, { history: "replace" });
  }, [pageValid, setRawPage]);

  const query = useSecurityEvents(page);
  const [lastData, setLastData] = useState<Events>();
  if (query.data && query.data !== lastData) setLastData(query.data);
  const data = query.data ?? (query.isError ? lastData : undefined);
  const totalPages = data ? Math.max(1, Math.ceil(data.meta.total / eventsPerPage)) : 1;

  const headingRef = useRef<HTMLHeadingElement>(null);
  const goTo = (next: number) => {
    void setRawPage(String(next));
    headingRef.current?.focus();
  };

  return (
    <section aria-labelledby="atividades" className="space-y-4">
      <h2 id="atividades" ref={headingRef} tabIndex={-1} className="sr-only">
        Atividades
      </h2>
      {query.isError && (
        <ErrorState
          description="Não foi possível carregar sua atividade."
          retrying={query.isFetching}
          onRetry={() => {
            void query.refetch();
            headingRef.current?.focus();
          }}
        />
      )}
      {!data && query.isPending && <ActivitiesSkeleton />}
      {data?.meta.total === 0 && (
        <EmptyState
          icon={ShieldCheck}
          title="Nenhuma atividade ainda"
          description="O que acontecer com seu acesso e seus dados a partir de agora aparece aqui."
        />
      )}
      {data && data.data.length === 0 && data.meta.total > 0 && (
        <EmptyState
          icon={ShieldCheck}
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
          <Card className="gap-0 py-0">
            <ul className="divide-y">
              {data.data.map((event) => (
                <EventRow key={event.id} event={event} />
              ))}
            </ul>
          </Card>
          {data.meta.total > eventsPerPage && (
            <Pagination page={page} totalPages={totalPages} total={data.meta.total} onPageChange={goTo} />
          )}
        </>
      )}
    </section>
  );
}

function EventRow({ event: { event, occurred_at, is_current_session } }: { event: SecurityEvent }) {
  const { icon: Icon, title, detail, highlight } = eventTexts[event] ?? otherEvent;
  return (
    <li className="flex items-start gap-3 p-4">
      <Icon className={cn("mt-0.5 size-5 shrink-0", highlight ? "text-warning" : "text-muted-foreground")} aria-hidden />
      <div className="flex min-w-0 flex-1 flex-col gap-1 md:flex-row md:justify-between md:gap-4">
        <div className="min-w-0 space-y-1">
          <p className="font-semibold">{title}</p>
          {detail && <p className="text-sm">{detail}</p>}
        </div>
        <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground md:shrink-0 md:flex-col md:items-end">
          <time dateTime={occurred_at} className="whitespace-nowrap tabular-nums">
            {formatDateTime(occurred_at)}
          </time>
          {is_current_session && <Badge variant="secondary">Nesta sessão</Badge>}
        </div>
      </div>
    </li>
  );
}

function ActivitiesSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-3">
        <span className="sr-only">Carregando atividades…</span>
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-20 w-full md:h-14" />
        ))}
      </div>
    </Delayed>
  );
}
