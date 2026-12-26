"use client";

import type { UseQueryResult } from "@tanstack/react-query";
import { createParser, useQueryState } from "nuqs";
import { useEffect } from "react";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { pageForbidden } from "@/components/shared/messages";
import { Pagination } from "@/components/shared/pagination";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { peoplePerPage } from "../api/use-people";

const pageParser = createParser({
  parse: (value) => (/^[1-9]\d{0,5}$/.test(value) ? Number(value) : null),
  serialize: String,
}).withDefault(1);

export function usePage(param: string) {
  const [page, setPage] = useQueryState(param, pageParser);
  return [useOwnAddress(page), setPage] as const;
}

export const isRefused = (error: unknown) =>
  error instanceof ApiError && (error.status === 401 || error.status === 403);

type People<Row> = { data: Row[]; meta: components["schemas"]["PageMeta"] };

export function PeopleSection<Row>({
  title,
  headingRef,
  query,
  page: [page, setPage],
  skeleton,
  onEmpty,
  children,
}: {
  title: string;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  query: UseQueryResult<People<Row>>;
  page: ReturnType<typeof usePage>;
  skeleton?: React.ReactNode;
  // For a section that leaves the screen when a new try finds nobody.
  onEmpty?: () => void;
  children: (rows: Row[], caption: string) => React.ReactNode;
}) {
  const { data, error, isFetching, isPlaceholderData, refetch } = query;
  const refused = isRefused(error);
  const totalPages = data ? Math.max(1, Math.ceil(data.meta.total / peoplePerPage)) : 1;
  const beyondEnd = Boolean(data) && !isPlaceholderData && page > totalPages;

  useEffect(() => {
    if (beyondEnd) void setPage(totalPages, { history: "replace" });
  }, [beyondEnd, setPage, totalPages]);

  const focusHeading = () => headingRef.current?.focus();

  return (
    <section className="space-y-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        {title}
      </h2>
      {error && refused && <ErrorState {...pageForbidden} />}
      {error && !refused && (
        <ErrorState
          description={retryAdvice(error)}
          retrying={isFetching}
          onRetry={() => {
            void refetch().then(({ data: read }) => {
              if (read?.meta.total === 0) onEmpty?.();
            });
            focusHeading();
          }}
        />
      )}
      {!data && !error && skeleton}
      {data && !refused && !beyondEnd && (
        <>
          {children(data.data, `${title}, página ${page} de ${totalPages}`)}
          {data.meta.total > peoplePerPage && (
            <Pagination
              page={page}
              totalPages={totalPages}
              total={data.meta.total}
              onPageChange={(next) => {
                void setPage(next, { history: "push" });
                focusHeading();
              }}
            />
          )}
        </>
      )}
    </section>
  );
}
