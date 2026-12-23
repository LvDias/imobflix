"use client";

import { useId, useRef } from "react";
import type { UseQueryResult } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

export function LastRecords<T extends { id: string }>({
  title,
  query,
  errorText,
  emptyText,
  children,
}: {
  title: string;
  query: UseQueryResult<T[], Error>;
  errorText: string;
  emptyText: string;
  children: (record: T, index: number) => React.ReactNode;
}) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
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
      {query.data && query.data.length > 0 && (
        <ul className="divide-y">
          {query.data.map((record, index) => (
            <li key={record.id} className="space-y-1 py-2">
              {children(record, index)}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
