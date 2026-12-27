"use client";

import { cn } from "cn";
import { useRef, useState } from "react";
import { Plus, ReceiptText, SearchX } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import { FinancePage } from "../../shared/components/finance-page";
import { floatingAction, underFloatingAction } from "../../shared/components/floating-action";
import { HeaderImportLink, ImportLink } from "../../shared/components/import-link";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { periodLabel, wholeYear, widerPeriods, type Period } from "../../shared/periods";
import { entriesPerPage, useEntries } from "../api/entries";
import { DownloadEntries } from "./download-entries";
import { EntryFiltersBar } from "./entry-filters";
import { EntryList, EntryTotals } from "./entry-list";
import { EntrySheets, useEntrySheets, type ShowFrom } from "./entry-sheets";
import { countOf, filterNames, noFilters, toEntryQuery, useEntryFilters } from "./use-entry-filters";

export function EntriesPage() {
  const sheets = useEntrySheets();
  const { filters } = useEntryFilters();
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <FinancePage
      title="Lançamentos"
      period={filters.comissao || filters.lancamento ? undefined : "month-or-year"}
      actions={
        <div className="flex flex-wrap gap-2">
          <HeaderImportLink />
          <Button
            variant="outline"
            className="h-11 max-md:flex-1 md:h-9"
            onClick={(event) => sheets.showFrom(event.currentTarget, { kind: "more" })}
          >
            Mais ações
          </Button>
          <Button
            className={floatingAction}
            onClick={(event) => sheets.showFrom(event.currentTarget, { kind: "new" })}
          >
            <Plus aria-hidden />
            Novo lançamento
          </Button>
        </div>
      }
      skeleton={<EntriesSkeleton />}
    >
      {({ book, period }) => (
        <div className={cn("space-y-6", underFloatingAction)}>
          <Entries key={book.id} book={book} period={period} showFrom={sheets.showFrom} headingRef={headingRef} />
          <EntrySheets key={`${book.id}-sheets`} sheets={sheets} book={book} period={period} headingRef={headingRef} />
        </div>
      )}
    </FinancePage>
  );
}

function Entries({
  book,
  period,
  showFrom,
  headingRef,
}: {
  book: Book;
  period: Period;
  showFrom: ShowFrom;
  headingRef: HeadingRef;
}) {
  const { filters, page, change, goTo } = useEntryFilters();
  const { setAddress } = useFinanceAddress();
  const searchRef = useRef<HTMLInputElement>(null);
  const query = useEntries(book.id, toEntryQuery(filters, period, page), filters.lancamento);
  const filtered = countOf(filters, filterNames) > 0;
  const everyPage = toEntryQuery(filters, period, 1);
  const total = query.isPlaceholderData || query.isError ? undefined : query.data?.meta.total;
  const searched = filters.busca !== "" && !filters.comissao && !filters.lancamento;
  const widerSearches = widerPeriods(period).map(({ year }) => (
    <Button
      key={year}
      variant="outline"
      className="h-11 md:h-9"
      onClick={() => {
        void setAddress({ ano: String(year), mes: wholeYear, pagina: null }, { history: "push" });
        headingRef.current?.focus();
      }}
    >
      Buscar em todo o ano de {year}
    </Button>
  ));
  const openPage = (next: number) => {
    goTo(next);
    headingRef.current?.focus();
  };

  return (
    <>
      <EntryFiltersBar bookId={book.id} filters={filters} onChange={change} searchRef={searchRef} />
      {(filters.comissao || filters.lancamento) && (
        <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
          <p className="text-sm">
            {filters.lancamento
              ? "Só o lançamento que você abriu."
              : "Só os lançamentos de uma comissão, de todas as datas."}
          </p>
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={() => {
              change({ comissao: "" });
              headingRef.current?.focus();
            }}
          >
            Ver todos os lançamentos
          </Button>
        </div>
      )}
      <FilterResult scope={JSON.stringify([filters, period])} total={total} />
      <section>
        <h2 ref={headingRef} tabIndex={-1} className="sr-only">
          Lista de lançamentos
        </h2>
        <FinanceBlock
          query={query}
          errorText="Não foi possível carregar os lançamentos."
          skeleton={<EntriesSkeleton />}
        >
          {({ data, meta, totals }) => {
            const pages = Math.max(1, Math.ceil(meta.total / entriesPerPage));
            if (meta.total === 0 && filters.lancamento) {
              return (
                <EmptyState
                  icon={SearchX}
                  title="Não encontramos este lançamento"
                  description="Ele pode ter sido excluído."
                />
              );
            }
            if (meta.total === 0) {
              const others = countOf({ ...filters, busca: "" }, filterNames) > 0;
              return filtered ? (
                <EmptyState
                  icon={SearchX}
                  title={
                    searched
                      ? `Nada em ${periodLabel(period)}${others ? " com esses filtros" : ""}`
                      : "Nenhum lançamento com esses filtros"
                  }
                  description={
                    searched ? "A busca olha só o período escolhido." : "Confira a busca, o período ou tire algum filtro."
                  }
                  action={
                    <div className="flex flex-wrap justify-center gap-2">
                      {searched && widerSearches}
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        onClick={() => {
                          change(noFilters);
                          searchRef.current?.focus();
                        }}
                      >
                        Limpar filtros
                      </Button>
                    </div>
                  }
                />
              ) : (
                <EmptyState
                  icon={ReceiptText}
                  title={`Nenhum lançamento em ${periodLabel(period)}`}
                  description="Registre o que entrou e o que saiu ou importe o extrato do banco, em OFX ou CSV."
                  action={
                    <div className="flex flex-wrap justify-center gap-2">
                      <Button
                        variant="outline"
                        className="h-11 md:h-9"
                        onClick={(event) => showFrom(event.currentTarget, { kind: "new" })}
                      >
                        Novo lançamento
                      </Button>
                      <ImportLink />
                    </div>
                  }
                />
              );
            }
            if (data.length === 0) {
              return (
                <EmptyState
                  icon={ReceiptText}
                  title="Esta página não existe"
                  description="A lista tem menos páginas do que o endereço pede."
                  action={
                    <Button variant="outline" className="h-11 md:h-9" onClick={() => openPage(1)}>
                      Ir para a primeira página
                    </Button>
                  }
                />
              );
            }
            return (
              <div className="space-y-6">
                <EntryTotals totals={totals} hasCancelled={data.some(({ status }) => status === "cancelled")} />
                {!filters.lancamento && (
                  <DownloadEntries
                    key={JSON.stringify(everyPage)}
                    bookId={book.id}
                    query={everyPage}
                    title={`Lançamentos de ${filters.comissao ? "uma comissão" : periodLabel(period)}`}
                    notes={[
                      filters.comissao
                        ? "Só os lançamentos de uma comissão, de todas as datas."
                        : `Período: ${periodLabel(period)}.`,
                      `Livro: ${book.name}`,
                      ...(countOf({ ...filters, comissao: "" }, filterNames) > 0
                        ? ["Só os lançamentos dos filtros escolhidos."]
                        : []),
                    ]}
                  />
                )}
                <EntryList
                  entries={data}
                  showFrom={showFrom}
                  caption={
                    filters.lancamento
                      ? "Lançamento aberto pelo link"
                      : `Lançamentos ${filters.comissao ? "da comissão" : `de ${periodLabel(period)}`}, página ${meta.page} de ${pages}`
                  }
                />
                {pages > 1 && (
                  <Pagination page={meta.page} totalPages={pages} total={meta.total} onPageChange={openPage} />
                )}
                {searched && !period.wholeYear && (
                  <div className="space-y-2">
                    <p className="text-sm text-muted-foreground">Esta busca olhou só {periodLabel(period)}.</p>
                    <div className="flex flex-wrap gap-2">{widerSearches}</div>
                  </div>
                )}
              </div>
            );
          }}
        </FinanceBlock>
      </section>
    </>
  );
}

function FilterResult({ scope, total }: { scope: string; total?: number }) {
  const [message, setMessage] = useState({ scope, text: "" });
  const current = message.scope === scope;
  if (!current && total !== undefined) {
    setMessage({ scope, text: `${total} ${total === 1 ? "lançamento" : "lançamentos"}.` });
  }
  return (
    <p role="status" className="sr-only">
      {current && message.text}
    </p>
  );
}

function EntriesSkeleton() {
  return (
    <div className="space-y-2">
      {Array.from({ length: 8 }, (_, index) => (
        <Skeleton key={index} className="h-14 w-full" />
      ))}
    </div>
  );
}
