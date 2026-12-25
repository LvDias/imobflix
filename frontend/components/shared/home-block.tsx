"use client";

import { useId, useLayoutEffect, useRef } from "react";
import { CircleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Delayed } from "./delayed";
import { focusNext } from "./focus-next";
import { shownTitle } from "./shown-element";

// In the place of a notice until it is known if there is something to say: the blocks after it wait for that, so that it
// does not push them from under a finger. Only for the first answer: a failure must not hold them.
export function NoticeWait({ query }: { query: { isLoading: boolean; failureCount: number } }) {
  return query.isLoading && query.failureCount === 0 ? <span data-loading hidden /> : null;
}

// Of a block that is there only with something to say: a failure is, also while it tries again.
export const hasFailed = (query: { data?: unknown; errorUpdateCount: number }) =>
  query.data === undefined && query.errorUpdateCount > 0;

// A block may leave by itself. Only when it had the focus does the title of the page take it.
function useLandingAfterBlock() {
  const ref = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const block = ref.current;
    return () => {
      if (!block?.contains(document.activeElement)) return;
      const title = shownTitle();
      setTimeout(() => {
        // Not when the whole page was left.
        if (!block.isConnected && title === shownTitle()) focusNext(null, title);
      });
    };
  }, []);
  return ref;
}

// Of a link to the whole list: how many are not in the block.
export const withMore = (text: string, more: number) => (more > 0 ? `${text} (mais ${more})` : text);

export function HomeBlock({
  title,
  count,
  showsCount = true,
  empty,
  query,
  headingRef,
  action,
  children,
}: {
  title: string;
  count: number | undefined;
  // Not when there may be more than the ones shown.
  showsCount?: boolean;
  empty: React.ReactNode;
  query: { isLoadingError: boolean; refetch: () => unknown };
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  const id = useId();
  const ref = useLandingAfterBlock();
  const isLoading = count === undefined && !query.isLoadingError;
  return (
    <section ref={ref} aria-labelledby={id} data-loading={isLoading || undefined} className="h-full">
      <Card className="h-full gap-4 p-4">
        <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          {title}{" "}
          {showsCount && count !== undefined && <span className="tabular-nums">({count})</span>}
        </h2>
        {isLoading && <LoadingRows />}
        {count === undefined && query.isLoadingError && (
          <div role="alert" className="flex flex-wrap items-center gap-2 text-sm">
            <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
            Não foi possível carregar.
            <Button
              variant="outline"
              className="h-11 md:h-9"
              onClick={() => {
                headingRef.current?.focus();
                void query.refetch();
              }}
            >
              Tentar novamente
            </Button>
          </div>
        )}
        {count === 0 && (typeof empty === "string" ? <p className="text-sm text-muted-foreground">{empty}</p> : empty)}
        {Boolean(count) && children}
        {action && <div className="mt-auto">{action}</div>}
      </Card>
    </section>
  );
}

function LoadingRows() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-2">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
      </div>
    </Delayed>
  );
}
