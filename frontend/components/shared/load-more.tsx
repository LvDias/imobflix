"use client";

import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { useKeptFocus } from "./focus-next";
import { LoadFailure } from "./load-failure";
import { useLoadMore } from "./use-load-more";

export function LoadMore({
  query,
  listRef,
  rowSelector = ":scope > *",
  children,
}: {
  query: Pick<UseInfiniteQueryResult, "hasNextPage" | "isFetchingNextPage" | "isFetchNextPageError"> & {
    fetchNextPage: () => Promise<{ isError: boolean }>;
  };
  listRef: React.RefObject<HTMLElement | null>;
  rowSelector?: string;
  children: string;
}) {
  const { hasNextPage, isFetchingNextPage, isFetchNextPageError } = query;
  const { buttonRef, moveOn } = useKeptFocus();
  const rows = () => [...(listRef.current?.querySelectorAll<HTMLElement>(rowSelector) ?? [])];
  const load = useLoadMore(query, rows, moveOn);

  if (!hasNextPage) return null;
  if (isFetchNextPageError && !isFetchingNextPage) {
    return (
      <LoadFailure buttonRef={buttonRef} onRetry={() => void load()}>
        Não foi possível carregar mais.
      </LoadFailure>
    );
  }
  return (
    <Button
      ref={buttonRef}
      variant="outline"
      className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto md:self-start"
      aria-disabled={isFetchingNextPage}
      onClick={isFetchingNextPage ? undefined : () => void load()}
    >
      {isFetchingNextPage ? "Carregando…" : children}
    </Button>
  );
}
