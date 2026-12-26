"use client";

import { Building2, KeyRound } from "lucide-react";
import Link from "next/link";
import { createParser, parseAsInteger, useQueryStates } from "nuqs";
import { useRef, useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { Delayed } from "@/components/shared/delayed";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { LoadFailure } from "@/components/shared/load-failure";
import { LoadingRows } from "@/components/shared/loading-rows";
import { parseAsOption } from "@/components/shared/option-parser";
import { PageHeader } from "@/components/shared/page-header";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { rentalsPerPage, useDueRentals, useRentalSums } from "../api/use-due-rentals";
import { DueMonthPicker, emptyText, MonthRentalList, MonthSumsList, RentalFilters } from "./month-rentals";

const address = {
  mes: createParser({
    parse: (value) => (/^20\d{2}-(0[1-9]|1[0-2])$/.test(value) ? value : null),
    serialize: String,
  }),
  mostrar: parseAsOption({ late: "Atraso", toTransfer: "Repassar", feeToReceive: "Taxa", toCheck: "Conferir" }),
  pagina: parseAsInteger.withDefault(1),
};

export function DueRentalsPage({ areas }: { areas: React.ReactNode }) {
  const [{ mes, mostrar, pagina }, setAddress] = useQueryStates(address);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [showsOthers, setShowsOthers] = useState(false);
  const current = businessDate().slice(0, 7);
  const month = mes ?? current;
  const filter = mostrar ?? "all";
  const page = Math.max(1, pagina);
  const sums = useRentalSums(month);
  const list = useDueRentals(month, filter, page);
  const ofMonth = sums.isPlaceholderData ? undefined : sums.data;
  const failed = sums.isLoadingError || list.isLoadingError;
  const isStale = !failed && (sums.isRefetchError || list.isRefetchError);
  const isFetching = sums.isFetching || list.isFetching;
  const total = list.data?.total ?? 0;

  function retry() {
    headingRef.current?.focus();
    for (const query of [sums, list]) if (query.isError) void query.refetch();
  }

  function goTo(next: number) {
    void setAddress({ pagina: next === 1 ? null : next }, { history: "push" });
    headingRef.current?.focus();
  }

  return (
    <div className="space-y-6">
      <PageHeader title="Aluguéis do mês" description="Só os aluguéis com o controle mês a mês ligado." />
      {areas}
      <DueMonthPicker
        month={month}
        last={sums.data?.last ?? current}
        count={ofMonth?.counts.all}
        onChange={(next) => void setAddress({ mes: next === current ? null : next, pagina: null })}
      />
      {!failed &&
        (ofMonth ? (
          <MonthSumsList
            sums={ofMonth.sums}
            hasToCheck={ofMonth.counts.toCheck > 0}
            showsOthers={showsOthers}
            onToggleOthers={() => setShowsOthers(!showsOthers)}
          />
        ) : (
          <LoadingSums />
        ))}
      <RentalFilters
        value={filter}
        counts={sums.data?.counts}
        onChange={(next) => void setAddress({ mostrar: next === "all" ? null : next, pagina: null })}
      />
      <section className="space-y-4">
        <h2 ref={headingRef} tabIndex={-1} className="sr-only">
          Lista de aluguéis
        </h2>
        {failed && (
          <ErrorState description="Não foi possível carregar os aluguéis." retrying={isFetching} onRetry={retry} />
        )}
        {isStale && (
          <LoadFailure retrying={isFetching} onRetry={retry}>
            Não foi possível atualizar os aluguéis.
          </LoadFailure>
        )}
        {!failed && !list.data && <LoadingRows rows={5} />}
        {!failed && list.data && total === 0 && (
          <EmptyState
            icon={KeyRound}
            title={emptyText(filter, month)}
            // The API does not tell an account without the control from a month without rents.
            description={
              filter === "all"
                ? "Aqui aparecem os aluguéis que você administra, menos os de temporada. No imóvel, registre a locação com Sim em Você administra este aluguel? e toque em Controlar o mês a mês. Se respondeu Não, mude em Mais ações, Corrigir."
                : undefined
            }
            action={
              filter === "all" && (
                <Button asChild variant="outline" className="h-11 md:h-9">
                  <Link href="/imoveis?situacao=todas">Ver imóveis</Link>
                </Button>
              )
            }
          />
        )}
        {!failed && list.data && total > 0 && list.data.rows.length === 0 && (
          <EmptyState
            icon={Building2}
            title="Esta página não existe"
            description="A lista tem menos páginas do que o endereço pede."
            action={
              <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
                Ir para a primeira página
              </Button>
            }
          />
        )}
        {!failed && list.data && list.data.rows.length > 0 && (
          <>
            <MonthRentalList rentals={list.data.rows} />
            {total > rentalsPerPage && (
              <Pagination page={page} totalPages={Math.ceil(total / rentalsPerPage)} total={total} onPageChange={goTo} />
            )}
          </>
        )}
      </section>
    </div>
  );
}

function LoadingSums() {
  return (
    <Delayed>
      <div aria-hidden className="space-y-4">
        <div className="grid grid-cols-2 gap-4">
          <Skeleton className="h-20 w-full" />
          <Skeleton className="h-20 w-full" />
        </div>
        <Skeleton className="h-11 w-full" />
      </div>
    </Delayed>
  );
}
