"use client";

import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { Button } from "@/components/ui/button";
import { LoadFailure } from "./load-failure";
import { useLoadMore } from "./use-load-more";

// The button and the notice of a failure take the place of each other: who had the focus in the one that leaves
// goes to the one that arrives in the same drawing.
function useKeptFocus() {
  const hadFocus = useRef(false);
  useEffect(() => {
    hadFocus.current = false;
    return () => {
      hadFocus.current = false;
    };
  });
  return useCallback((button: HTMLButtonElement | null) => {
    if (!button) return;
    if (hadFocus.current) button.focus();
    return () => {
      hadFocus.current = document.activeElement === button;
    };
  }, []);
}

export function LoadMore({
  query,
  listRef,
  children,
}: {
  query: Pick<UseInfiniteQueryResult, "hasNextPage" | "isFetchingNextPage" | "isFetchNextPageError"> & {
    fetchNextPage: () => Promise<{ isError: boolean }>;
  };
  listRef: React.RefObject<HTMLElement | null>;
  children: string;
}) {
  const { hasNextPage, isFetchingNextPage, isFetchNextPageError } = query;
  const load = useLoadMore(query, () =>
    [...(listRef.current?.children ?? [])].filter((row) => row instanceof HTMLElement),
  );

  const buttonRef = useKeptFocus();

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
