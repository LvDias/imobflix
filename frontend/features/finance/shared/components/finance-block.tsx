"use client";

import { createContext, useContext, useEffect, useRef } from "react";
import { useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { cn } from "cn";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { ApiError } from "@/lib/api/client";
import { booksKey } from "../api/use-books";
import { BookNotFound } from "./book-states";

export function keepWithinBook(bookId: string) {
  return <T,>(previous: T | undefined, query: { queryKey: readonly unknown[] } | undefined) =>
    query?.queryKey[1] === bookId ? previous : undefined;
}

export const ReportLostBook = createContext<(() => void) | null>(null);

const statusOf = (error: Error | null) => (error instanceof ApiError ? error.status : undefined);

export function showsOnlyError({ data, error }: UseQueryResult<unknown, Error>) {
  return error !== null && (data === undefined || [401, 403, 404].includes(statusOf(error) ?? 0));
}

export function FinanceBlock<T>({
  query,
  errorText,
  skeleton,
  children,
}: {
  query: UseQueryResult<T, Error>;
  errorText: string;
  skeleton: React.ReactNode;
  children: (data: T) => React.ReactNode;
}) {
  const client = useQueryClient();
  const reportLostBook = useContext(ReportLostBook);
  const ref = useRef<HTMLDivElement>(null);
  const gone = statusOf(query.error) === 404;
  const onlyError = showsOnlyError(query);

  useEffect(() => {
    if (!gone) return;
    void client.invalidateQueries({ queryKey: booksKey });
    reportLostBook?.();
  }, [gone, client, reportLostBook]);

  if (gone) return reportLostBook ? null : <BookNotFound />;
  const { data } = query;
  return (
    <div
      ref={ref}
      tabIndex={-1}
      aria-busy={data === undefined ? query.isPending : query.isPlaceholderData}
      className={cn("transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
    >
      {data !== undefined && !onlyError && children(data)}
      {onlyError && (
        <ErrorState
          description={errorText}
          retrying={query.isFetching}
          onRetry={() => {
            ref.current?.focus();
            void query.refetch();
          }}
        />
      )}
      {query.isPending && <BlockSkeleton>{skeleton}</BlockSkeleton>}
    </div>
  );
}

export function BlockSkeleton({ children }: { children: React.ReactNode }) {
  return (
    <Delayed>
      <span className="sr-only">Carregando…</span>
      {children}
    </Delayed>
  );
}
