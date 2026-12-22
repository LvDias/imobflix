import { useEffect, useRef } from "react";
import type { UseInfiniteQueryResult } from "@tanstack/react-query";

export function useLoadMore(fetchNextPage: UseInfiniteQueryResult["fetchNextPage"], rows: () => HTMLElement[]) {
  const shown = useRef<Set<HTMLElement>>(null);

  useEffect(() => {
    if (!shown.current) return;
    const added = rows().find((row) => !shown.current?.has(row));
    if (!added) return;
    shown.current = null;
    added.focus();
  });

  return async () => {
    shown.current = new Set(rows());
    const { isError } = await fetchNextPage();
    if (isError) shown.current = null;
  };
}
