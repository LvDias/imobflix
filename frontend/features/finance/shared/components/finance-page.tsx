"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { ErrorState } from "@/components/shared/error-state";
import { Skeleton } from "@/components/ui/skeleton";
import { financeKey, useBooks, type Book } from "../api/use-books";
import { periodLabel, readPeriod, type Period, type PeriodKind } from "../periods";
import { BookPicker } from "./book-picker";
import { BookNotFound, NoBooks } from "./book-states";
import { BlockSkeleton, ReportLostBook } from "./finance-block";
import { FinanceHeader } from "./finance-header";
import { PeriodPicker } from "./period-picker";
import { useFinanceAddress } from "./use-finance-address";

export function FinancePage({
  title,
  description,
  actions,
  period: kind,
  skeleton,
  children,
}: {
  title: string;
  description?: string;
  actions?: React.ReactNode;
  period?: PeriodKind;
  skeleton: React.ReactNode;
  children: (context: { book: Book; period: Period }) => React.ReactNode;
}) {
  const query = useBooks();
  const { livro, ano, mes, setAddress, openBook } = useFinanceAddress();
  const contentRef = useRef<HTMLDivElement>(null);
  const { period, yearValid, monthValid } = readPeriod(kind ?? "month", ano, mes);
  const books = query.data;
  const [lostId, setLostId] = useState<string>();
  const listed = livro === null ? books?.[0] : books?.find(({ id }) => id === livro);
  const book = listed?.id === lostId ? undefined : listed;
  const firstBook = livro === null ? book?.id : undefined;
  const wrongYear = kind && !yearValid;
  const wrongMonth = kind && !monthValid;

  useEffect(() => {
    if (!firstBook && !wrongYear && !wrongMonth) return;
    void setAddress(
      { ...(firstBook && { livro: firstBook }), ...(wrongYear && { ano: null }), ...(wrongMonth && { mes: null }) },
      { history: "replace" },
    );
  }, [firstBook, wrongYear, wrongMonth, setAddress]);

  const empty = books?.length === 0;
  const lost = books && !empty && !book;
  const showing = book && (kind ? `${periodLabel(period)}, livro ${book.name}` : `o livro ${book.name}`);
  return (
    <div className="space-y-6">
      <FinanceHeader
        title={empty ? "Financeiro" : title}
        description={empty ? undefined : description}
        actions={book && actions}
        nav={!empty && !lost}
        pickers={
          !empty &&
          !lost && (
            <>
              {books && book && (
                <div className="md:max-w-80 md:min-w-0 md:flex-1">
                  <BookPicker books={books} book={book} onChange={openBook} />
                </div>
              )}
              {query.isPending && <Skeleton className="mt-[22px] h-11 w-full md:h-9 md:max-w-80 md:flex-1" />}
              {kind && <PeriodPicker kind={kind} period={period} />}
            </>
          )
        }
      />
      <div ref={contentRef} tabIndex={-1} aria-busy={query.isPending}>
        {query.isPending && <BlockSkeleton>{skeleton}</BlockSkeleton>}
        {query.isLoadingError && (
          <ErrorState
            description="Não foi possível carregar os seus livros."
            onRetry={() => {
              contentRef.current?.focus();
              void query.refetch();
            }}
          />
        )}
        {empty && <NoBooks />}
        {lost && <BookNotFound onLeave={() => setLostId(undefined)} />}
        {book && (
          <BookContent bookId={book.id} onLost={setLostId}>
            {children({ book, period })}
          </BookContent>
        )}
      </div>
      {book && <Showing text={`Mostrando ${showing}.`} bookId={book.id} />}
    </div>
  );
}

function BookContent({
  bookId,
  onLost,
  children,
}: {
  bookId: string;
  onLost: (bookId: string) => void;
  children: React.ReactNode;
}) {
  const report = useCallback(() => onLost(bookId), [onLost, bookId]);
  return <ReportLostBook value={report}>{children}</ReportLostBook>;
}

function Showing({ text, bookId }: { text: string; bookId: string }) {
  const ref = useRef<HTMLParagraphElement>(null);
  const shown = useRef(text);
  const client = useQueryClient();
  const queryKey = financeKey(bookId);
  const fetching = useIsFetching({ queryKey });

  useEffect(() => {
    if (!ref.current || shown.current === text) return;
    const queries = client.getQueryCache().findAll({ queryKey: financeKey(bookId), type: "active" });
    if (queries.some(({ state }) => state.fetchStatus === "fetching")) return;
    if (queries.length > 0 && queries.every(({ state }) => state.status === "error")) return;
    shown.current = text;
    ref.current.textContent = text;
  }, [text, bookId, fetching, client]);

  return <p ref={ref} role="status" className="sr-only" />;
}
