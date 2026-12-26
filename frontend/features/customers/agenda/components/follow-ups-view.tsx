"use client";

import { CalendarCheck, CircleAlert, SearchX } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { FollowUpItem } from "@/features/customers/shared/components/follow-up-item";
import { NewFollowUpButton, type FollowUp } from "@/features/customers/shared/components/follow-ups";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { useHasNoContacts } from "@/features/customers/shared/api/use-no-contacts";
import { useCurrentUser } from "@/lib/session";
import type { useLateFollowUps, useNextFollowUps, useTodayFollowUps } from "../api/use-agenda";
import { listClass } from "@/features/customers/shared/components/list-class";
import { LoadMore } from "@/features/customers/shared/components/load-more";

export function FollowUpsView({
  late,
  today,
  next,
  filtered,
  unassigned,
  inAgency,
  onShowMine,
}: {
  late: ReturnType<typeof useLateFollowUps>;
  today: ReturnType<typeof useTodayFollowUps>;
  next: ReturnType<typeof useNextFollowUps>;
  filtered: boolean;
  unassigned: boolean;
  inAgency: boolean;
  onShowMine: () => void;
}) {
  const viewRef = useRef<HTMLElement>(null);
  const lateRef = useRef<HTMLHeadingElement>(null);
  const queries = [late, today, next];
  const retrying = queries.some(({ isFetching }) => isFetching);
  const failed = queries.some(({ isLoadingError }) => isLoadingError);
  const outdated = queries.some(({ isRefetchError }) => isRefetchError);
  const loaded = late.data && today.data && next.data && { late: late.data, today: today.data, next: next.data };
  const lateText = loaded && `${loaded.late.total} ${loaded.late.total === 1 ? "atrasado" : "atrasados"}`;
  const total = loaded ? loaded.late.total + loaded.today.length + loaded.next.total : 0;

  function retry() {
    viewRef.current?.focus();
    for (const query of queries) if (query.isError) void query.refetch();
  }

  return (
    <section ref={viewRef} tabIndex={-1} aria-label="Follow-ups" className="space-y-6">
      {!loaded && !failed && <LoadingRows rows={6} />}
      {!loaded && failed && (
        <ErrorState description="Não foi possível carregar sua agenda." retrying={retrying} onRetry={retry} />
      )}
      {loaded && outdated && (
        <LoadFailure retrying={retrying} onRetry={retry}>
          Não foi possível atualizar sua agenda.
        </LoadFailure>
      )}
      {loaded && total === 0 && <NoFollowUps filtered={filtered} onShowMine={onShowMine} />}
      {loaded && total > 0 && (
        <>
          {unassigned && (
            <p className="text-sm text-muted-foreground">
              Estes follow-ups eram de quem saiu da conta{inAgency && " ou deixou de ver o cliente ou o negócio"}.
            </p>
          )}
          {loaded.late.total > 0 && (
            // Focusing the heading is what scrolls to it. The name is written whole: a browser would read the
            // hidden rest of a split one as "6 atrasados , ir para a lista".
            <Button
              variant="ghost"
              className="min-h-11 text-destructive"
              aria-label={`${lateText}, ir para a lista`}
              onClick={() => lateRef.current?.focus()}
            >
              <CircleAlert aria-hidden />
              <span className="tabular-nums">{lateText}</span>
            </Button>
          )}
          <Group
            title="Hoje"
            items={loaded.today.filter(({ id }) => !loaded.late.rows.some((row) => row.id === id))}
            empty="Nada para hoje."
            staysWhenEmpty={total > 1}
            viewRef={viewRef}
            handOver={unassigned}
          />
          <Group
            title="Atrasados"
            headingRef={lateRef}
            items={loaded.late.rows}
            total={loaded.late.total}
            query={late}
            more="Carregar mais atrasados"
            viewRef={viewRef}
            handOver={unassigned}
          />
          <Group
            title="Próximos"
            items={loaded.next.rows}
            total={loaded.next.total}
            query={next}
            first={5}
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
  first,
  more = "Carregar mais",
  viewRef,
  handOver,
  headingRef: given,
}: {
  title: string;
  items: FollowUp[];
  total?: number;
  empty?: string;
  staysWhenEmpty?: boolean;
  query?: React.ComponentProps<typeof LoadMore>["query"];
  // How many show before the person asks for the rest.
  first?: number;
  more?: string;
  viewRef: React.RefObject<HTMLElement | null>;
  handOver: boolean;
  headingRef?: React.RefObject<HTMLHeadingElement | null>;
}) {
  const id = useId();
  const ownRef = useRef<HTMLHeadingElement>(null);
  const headingRef = given ?? ownRef;
  const listRef = useRef<HTMLUListElement>(null);
  const [isWhole, setIsWhole] = useState(false);
  const rest = first === undefined || isWhole ? 0 : Math.max(items.length - first, 0);
  if (items.length === 0 && !empty) return null;
  return (
    <section aria-labelledby={id} className="space-y-3">
      <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        {title} <span className="tabular-nums">({total})</span>
      </h2>
      {items.length === 0 && <p className="text-sm text-muted-foreground">{empty}</p>}
      {items.length > 0 && (
        <ul ref={listRef} className={listClass}>
          {items.slice(0, items.length - rest).map((followUp) => (
            <FollowUpItem
              key={followUp.id}
              followUp={followUp}
              headingRef={items.length > 1 || staysWhenEmpty ? headingRef : viewRef}
              handOver={handOver}
              reach
            />
          ))}
        </ul>
      )}
      {query && (
        <LoadMore query={rest > 0 ? alreadyRead(() => setIsWhole(true)) : query} listRef={listRef}>
          {rest > 0 ? `Mostrar mais ${rest}` : more}
        </LoadMore>
      )}
    </section>
  );
}

// The rest of what was read, shown as one more page: the focus goes to the first new one.
const alreadyRead = (show: () => void) => ({
  hasNextPage: true,
  isFetchingNextPage: false,
  isFetchNextPageError: false,
  fetchNextPage: async () => {
    show();
    return { isError: false };
  },
});
