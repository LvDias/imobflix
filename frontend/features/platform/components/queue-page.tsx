"use client";

import { useRef } from "react";
import { parseAsInteger, parseAsStringLiteral, useQueryStates } from "nuqs";
import { cn } from "cn";
import { CircleCheck, SearchX } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { useChecks } from "../api/use-checks";
import { opensElsewhere, queuePath } from "./area-link";
import { CheckRows, LoadingChecks, type ListName } from "./check-rows";
import { CheckSearch } from "./check-search";

const listNames: ListName[] = ["conferir", "de-novo", "buscar"];
const titles: Record<ListName, string> = {
  conferir: "Para conferir",
  "de-novo": "Conferir de novo",
  buscar: "Buscar uma inscrição",
};
const address = {
  lista: parseAsStringLiteral(listNames).withDefault("conferir"),
  pagina: parseAsInteger.withDefault(1),
};

export function QueuePage() {
  const [{ lista, pagina }, setAddress] = useQueryStates(address, { history: "push" });
  const headingRef = useRef<HTMLHeadingElement>(null);
  const page = lista === "buscar" ? 1 : Math.max(1, pagina);
  // The search reads the first list too: the counts of the two are always in sight.
  const query = useChecks(lista === "de-novo" ? "due" : "waiting", page);
  const counts = query.data?.counts;
  const countOf = { conferir: counts?.waiting, "de-novo": counts?.due, buscar: undefined };

  const show = (next: { lista?: ListName; pagina: number | null }) => {
    void setAddress(next);
    headingRef.current?.focus();
  };

  return (
    <div className="space-y-6">
      <PageHeader title="CRECI" />
      <nav aria-label="Listas">
        <ul className="flex flex-col gap-x-6 md:flex-row">
          {listNames.map((name) => (
            <li key={name}>
              <a
                href={name === "conferir" ? queuePath : `${queuePath}?lista=${name}`}
                aria-current={name === lista ? "page" : undefined}
                className={cn("inline-flex min-h-11 items-center text-sm underline", name === lista ? "font-semibold" : "text-primary")}
                onClick={(event) => {
                  if (opensElsewhere(event)) return;
                  event.preventDefault();
                  show({ lista: name, pagina: null });
                }}
              >
                {titles[name]}
                {countOf[name] !== undefined && ` (${countOf[name]})`}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <section className="space-y-4">
        <h2 ref={headingRef} tabIndex={-1} className="sr-only">
          {titles[lista]}
        </h2>
        {lista === "buscar" ? (
          <CheckSearch />
        ) : (
          <List list={lista} page={page} query={query} onPage={(next) => show({ pagina: next })} />
        )}
      </section>
    </div>
  );
}

function List({
  list,
  page,
  query,
  onPage,
}: {
  list: "conferir" | "de-novo";
  page: number;
  query: ReturnType<typeof useChecks>;
  onPage: (page: number) => void;
}) {
  const answer = query.isPlaceholderData ? undefined : query.data;
  return (
    <>
      {query.isError && (
        <ErrorState
          description="Não foi possível carregar os pedidos."
          retrying={query.isFetching}
          onRetry={() => void query.refetch()}
        />
      )}
      {!answer && !query.isError && <LoadingChecks />}
      {answer && answer.data.length === 0 && <Empty list={list} total={answer.meta.total} onFirst={() => onPage(1)} />}
      {answer && answer.data.length > 0 && (
        <>
          <CheckRows list={list} rows={answer.data} isReading={query.isFetching} />
          {answer.meta.total > answer.meta.per_page && (
            <Pagination
              page={page}
              totalPages={Math.ceil(answer.meta.total / answer.meta.per_page)}
              total={answer.meta.total}
              onPageChange={onPage}
            />
          )}
        </>
      )}
    </>
  );
}

function Empty({ list, total, onFirst }: { list: "conferir" | "de-novo"; total: number; onFirst: () => void }) {
  if (total > 0) {
    return (
      <EmptyState
        icon={SearchX}
        title="Esta página não existe"
        description="A lista tem menos páginas do que o endereço pede."
        action={
          <Button variant="outline" className="h-11 md:h-9" onClick={onFirst}>
            Ir para a primeira página
          </Button>
        }
      />
    );
  }
  if (list === "de-novo") return <EmptyState icon={CircleCheck} title="Nada para conferir de novo hoje" />;
  return (
    <EmptyState
      icon={CircleCheck}
      title="Nenhum pedido na fila"
      description="Quando um corretor pedir a conferência, ele aparece aqui."
    />
  );
}
