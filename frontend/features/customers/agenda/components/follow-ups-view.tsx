"use client";

import { CalendarCheck, SearchX } from "lucide-react";
import Link from "next/link";
import { useId, useRef } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { isLate } from "@/features/customers/shared/components/dates";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { NewFollowUpButton, type FollowUp } from "@/features/customers/shared/components/follow-ups";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useHasNoContacts } from "@/features/customers/shared/api/use-no-contacts";
import { useCurrentUser } from "@/lib/session";
import type { useFollowUpsUntilToday, useNextFollowUps } from "../api/use-agenda";
import { listClass } from "@/features/customers/shared/components/list-class";
import { LoadMore } from "@/features/customers/shared/components/load-more";

export function FollowUpsView({
  untilToday,
  next,
  filtered,
  unassigned,
  inAgency,
  onShowMine,
}: {
  untilToday: ReturnType<typeof useFollowUpsUntilToday>;
  next: ReturnType<typeof useNextFollowUps>;
  filtered: boolean;
  unassigned: boolean;
  inAgency: boolean;
  onShowMine: () => void;
}) {
  const viewRef = useRef<HTMLElement>(null);
  const retrying = untilToday.isFetching || next.isFetching;
  const failed = untilToday.isLoadingError || next.isLoadingError;
  const loaded = untilToday.data && next.data && { due: untilToday.data, next: next.data };

  function retry() {
    viewRef.current?.focus();
    if (untilToday.isError) void untilToday.refetch();
    if (next.isError) void next.refetch();
  }

  return (
    <section ref={viewRef} tabIndex={-1} aria-label="Follow-ups" className="space-y-6">
      {!loaded && !failed && <LoadingRows rows={6} />}
      {!loaded && failed && (
        <ErrorState description="Não foi possível carregar sua agenda." retrying={retrying} onRetry={retry} />
      )}
      {loaded && (untilToday.isRefetchError || (next.isRefetchError && !next.isFetchNextPageError)) && (
        <LoadFailure retrying={retrying} onRetry={retry}>
          Não foi possível atualizar sua agenda.
        </LoadFailure>
      )}
      {loaded && loaded.due.length + loaded.next.total === 0 && <NoFollowUps filtered={filtered} onShowMine={onShowMine} />}
      {loaded && loaded.due.length + loaded.next.total > 0 && (
        <>
          {unassigned && (
            <p className="text-sm text-muted-foreground">
              Estes follow-ups eram de quem saiu da conta{inAgency && " ou deixou de ver o cliente ou o negócio"}.
            </p>
          )}
          <Group title="Atrasados" items={loaded.due.filter(isLate)} viewRef={viewRef} handOver={unassigned} />
          <Group
            title="Hoje"
            items={loaded.due.filter((followUp) => !isLate(followUp))}
            empty="Nada para hoje."
            staysWhenEmpty={loaded.due.length + loaded.next.total > 1}
            viewRef={viewRef}
            handOver={unassigned}
          />
          <Group
            title="Próximos"
            items={loaded.next.rows}
            total={loaded.next.total}
            query={next}
            viewRef={viewRef}
            handOver={unassigned}
          />
        </>
      )}
    </section>
  );
}

function NoFollowUps({ filtered, onShowMine }: { filtered: boolean; onShowMine: () => void }) {
  const { data: user } = useCurrentUser();
  const canRegister = Boolean(user?.workspace?.permissions.includes("customer:write"));
  const { data: noContacts, isLoading } = useHasNoContacts(!filtered && canRegister);
  if (isLoading) return null;
  if (!filtered && noContacts) {
    return (
      <EmptyState
        icon={CalendarCheck}
        title="Comece pelo primeiro cliente"
        description="Um follow-up é sempre de um cliente."
        action={
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href="/clientes?novo=1">Cadastrar cliente</Link>
          </Button>
        }
      />
    );
  }
  if (!filtered) {
    return (
      <EmptyState
        icon={CalendarCheck}
        title="Nenhum follow-up"
        description="Crie um para não esquecer a próxima conversa."
        action={<NewFollowUpButton variant="outline" />}
      />
    );
  }
  return (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado com estes filtros"
      description="Escolha outra pessoa ou volte para os seus."
      action={
        <Button variant="outline" className="h-11 md:h-9" onClick={onShowMine}>
          Limpar filtros
        </Button>
      }
    />
  );
}

function Group({
  title,
  items,
  total = items.length,
  empty,
  staysWhenEmpty = false,
  query,
  viewRef,
  handOver,
}: {
  title: string;
  items: FollowUp[];
  total?: number;
  empty?: string;
  staysWhenEmpty?: boolean;
  query?: React.ComponentProps<typeof LoadMore>["query"];
  viewRef: React.RefObject<HTMLElement | null>;
  handOver: boolean;
}) {
  const id = useId();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  if (items.length === 0 && !empty) return null;
  return (
    <section aria-labelledby={id} className="space-y-3">
      <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        {title} <span className="tabular-nums">({total})</span>
      </h2>
      {items.length === 0 && <p className="text-sm text-muted-foreground">{empty}</p>}
      {items.length > 0 && (
        <ul ref={listRef} className={listClass}>
          {items.map((followUp) => (
            <FollowUpItem
              key={followUp.id}
              followUp={followUp}
              headingRef={items.length > 1 || staysWhenEmpty ? headingRef : viewRef}
              handOver={handOver}
            />
          ))}
        </ul>
      )}
      {query && (
        <LoadMore query={query} listRef={listRef}>
          Carregar mais
        </LoadMore>
      )}
    </section>
  );
}
