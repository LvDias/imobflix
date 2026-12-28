"use client";

import { cn } from "cn";
import { useMutation } from "@tanstack/react-query";
import { Ban } from "lucide-react";
import { Fragment, useRef } from "react";
import { isRental } from "@/features/customers/shared/components/history-text";
import { isOpenStage } from "@/features/customers/shared/components/stage-rules";
import { LoadMore } from "@/features/customers/shared/components/load-more";
import { useCurrentUser } from "@/lib/session";
import type { Column } from "../api/use-deals";
import { DealCard } from "./deal-card";
import { stageHeadingId } from "./focus-deal";
import { sameSpot } from "./moves";
import { QuickCreate, type OnCreated } from "./quick-create";
import type { Drag } from "./use-drag";

export function BoardColumn({
  column,
  nextStage,
  drag,
  refused,
  canAdd,
  firstUse,
  cardProps,
  onLoadMore,
  onCreated,
}: {
  column: Column;
  nextStage?: Column["stage"];
  drag: Drag | null;
  refused: boolean;
  canAdd: boolean;
  firstUse: boolean;
  cardProps: (deal: Column["deals"][number]) => Omit<React.ComponentProps<typeof DealCard>, "deal" | "ended">;
  onLoadMore: (column: Column) => Promise<void>;
  onCreated: OnCreated;
}) {
  const { stage, deals, total } = column;
  const canClose = useCurrentUser().data?.workspace?.permissions.includes("deal:close");
  const listRef = useRef<HTMLUListElement>(null);
  const more = useMutation({ networkMode: "always", mutationFn: () => onLoadMore(column) });
  const gapIndex =
    drag && !refused && drag.target.stageId === stage.id && !sameSpot(drag.target, drag.from)
      ? drag.target.index
      : undefined;
  const aimed = refused && drag?.target.stageId === stage.id;
  const others = deals.filter(({ id }) => id !== drag?.deal.id);
  const gap = (
    <li
      aria-hidden
      data-gap
      className="flex h-16 shrink-0 items-center rounded-xl border-2 border-dashed border-primary bg-background px-3 text-sm"
    >
      <span className="truncate">{drag?.deal.customer.name}</span>
    </li>
  );

  return (
    <section
      aria-labelledby={stageHeadingId(stage.id)}
      data-stage={stage.id}
      className={cn(
        "relative flex w-[85%] shrink-0 snap-start flex-col gap-2 rounded-lg bg-muted p-2 md:w-72 lg:max-h-full lg:overflow-y-auto",
        refused && !aimed && "opacity-60",
      )}
    >
      {nextStage && (
        <a
          href={`#${stageHeadingId(nextStage.id)}`}
          className="sr-only rounded-md bg-background px-3 py-2 text-sm focus:not-sr-only"
          onClick={(event) => {
            event.preventDefault();
            document.getElementById(stageHeadingId(nextStage.id))?.focus();
          }}
        >
          Pular para {nextStage.name}
        </a>
      )}
      <div className="flex items-start gap-2 px-1">
        <h2 id={stageHeadingId(stage.id)} tabIndex={-1} className="min-w-0 scroll-m-4 font-semibold wrap-anywhere">
          {stage.name}
        </h2>
        <span className="text-muted-foreground tabular-nums">
          <span aria-hidden>{total}</span>
          <span className="sr-only">
            {total} {total === 1 ? "negócio" : "negócios"}
          </span>
        </span>
        {refused && <Ban className="ml-auto size-5 shrink-0" aria-hidden />}
      </div>
      {aimed && (
        <p aria-hidden className="px-1 text-sm">
          Não aceita este cartão.
        </p>
      )}
      {canAdd && isOpenStage(stage) && <QuickCreate stage={stage} onCreated={onCreated} />}
      {deals.length === 0 && gapIndex === undefined && (
        <div className="px-1 py-3 text-sm">
          {firstUse && stage.kind === "new" ? (
            <>
              <p className="font-semibold">Nenhum negócio ainda</p>
              <p className="text-muted-foreground">Adicione o primeiro com nome e WhatsApp.</p>
            </>
          ) : (
            <>
              <p className="text-muted-foreground">Nenhum negócio nesta etapa.</p>
              {stage.kind === "closed" && canClose && !isRental(stage) && (
                <p className="mt-2">
                  Para fechar um negócio, você vai precisar do CPF ou CNPJ, do RG e do endereço de quem compra.
                </p>
              )}
            </>
          )}
        </div>
      )}
      {(deals.length > 0 || gapIndex !== undefined) && (
        <ul
          ref={listRef}
          className={cn(
            "flex flex-col gap-2 lg:overflow-y-auto lg:p-0.5",
            // With an open form the whole column scrolls before the cards leave the screen.
            deals.length > 1 ? "lg:min-h-40" : "lg:shrink-0",
          )}
        >
          {deals.map((deal) => (
            <Fragment key={deal.id}>
              {gapIndex !== undefined && others[gapIndex]?.id === deal.id && gap}
              <DealCard deal={deal} ended={!isOpenStage(stage)} {...cardProps(deal)} />
            </Fragment>
          ))}
          {gapIndex !== undefined && gapIndex >= others.length && gap}
        </ul>
      )}
      {deals.length < total && (
        <p className="px-1 text-sm text-muted-foreground tabular-nums">
          Mostrando {deals.length} de {total}
        </p>
      )}
      <LoadMore
        listRef={listRef}
        query={{
          hasNextPage: deals.length < total,
          isFetchingNextPage: more.isPending,
          isFetchNextPageError: more.isError,
          fetchNextPage: () =>
            more.mutateAsync().then(
              () => ({ isError: false }),
              () => ({ isError: true }),
            ),
        }}
      >
        Carregar mais
      </LoadMore>
    </section>
  );
}
