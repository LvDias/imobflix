"use client";

import { useId, useRef, useState } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { Fold } from "@/components/shared/fold";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

export function LastRecords<T extends { id: string }>({
  title,
  query,
  errorText,
  emptyText,
  olderTitle,
  children,
}: {
  title: string;
  query: UseQueryResult<T[], Error>;
  errorText: string;
  emptyText: string;
  // Given, only the last one is in sight, and the others wait in one line with this title.
  olderTitle?: string;
  children: (record: T, index: number) => React.ReactNode;
}) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [showsOlder, setShowsOlder] = useState(false);
  const records = query.data ?? [];
  const inSight = olderTitle ? 1 : records.length;
  const listOf = (shown: T[], first: number) => (
    <ul className="divide-y">
      {shown.map((record, index) => (
        <li key={record.id} className="space-y-1 py-2">
          {children(record, first + index)}
        </li>
      ))}
    </ul>
  );
  return (
    <section aria-labelledby={id} aria-busy={query.isPending} className="space-y-2 text-sm">
      <h3 id={id} ref={headingRef} tabIndex={-1} className="font-semibold">
        {title}
      </h3>
      {query.isPending && (
        <>
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-10 w-full" />
        </>
      )}
      {query.isLoadingError && (
        <div role="alert" className="flex flex-wrap items-center gap-2">
          <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
          {errorText}
          <Button
            type="button"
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
      {query.data?.length === 0 && <p className="text-muted-foreground">{emptyText}</p>}
      {records.length > 0 && listOf(records.slice(0, inSight), 0)}
      {olderTitle && records.length > inSight && (
        <Fold
          title={olderTitle}
          summary={String(records.length - inSight)}
          isOpen={showsOlder}
          onToggle={() => setShowsOlder(!showsOlder)}
        >
          {listOf(records.slice(inSight), inSight)}
        </Fold>
      )}
    </section>
  );
}
