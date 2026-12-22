"use client";

import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { LoadFailure } from "./load-failure";
import { useLoadMore } from "./use-load-more";

export function LoadMore({
  query: { hasNextPage, isFetchingNextPage, isFetchNextPageError, fetchNextPage },
  listRef,
  children,
}: {
  query: Pick<UseInfiniteQueryResult, "hasNextPage" | "isFetchingNextPage" | "isFetchNextPageError"> & {
    fetchNextPage: () => Promise<{ isError: boolean }>;
  };
  listRef: React.RefObject<HTMLElement | null>;
  children: string;
}) {
  const load = useLoadMore(fetchNextPage, () =>
    [...(listRef.current?.children ?? [])].filter((row) => row instanceof HTMLElement),
  );

  if (!hasNextPage) return null;
  if (isFetchNextPageError && !isFetchingNextPage) {
    return <LoadFailure onRetry={() => void load()}>Não foi possível carregar mais.</LoadFailure>;
  }
  return (
    <Button
      variant="outline"
      className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto md:self-start"
      aria-disabled={isFetchingNextPage}
      onClick={isFetchingNextPage ? undefined : () => void load()}
    >
      {isFetchingNextPage ? "Carregando…" : children}
    </Button>
  );
}
