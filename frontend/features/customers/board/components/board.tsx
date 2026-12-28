"use client";

import { cn } from "cn";
import { useMutation } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ErrorState } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { placeDeal, type DealPlace } from "@/features/customers/shared/api/place-deal";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { localDateTime } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { isOpenStage, type Ending, type Passage } from "@/features/customers/shared/components/stage-rules";
import { useCurrentUser } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import { useBoard, useBoardCache, useRefreshDeals, type Column, type DealCard } from "../api/use-deals";
import { BoardColumn } from "./board-column";
import { LoadingBoard } from "./board-loading";
import { CardPreview } from "./deal-card";
import { areAllOf } from "./deal-details";
import { focusDeal, stageHeadingId } from "./focus-deal";
import { isRemoved, isStale, moveFailureText } from "./move-failure";
import { findSpot, moveCard, othersIn, sameSpot, toPlace, type Spot } from "./moves";
import { NothingFound, resultText } from "./nothing-found";
import type { DealAddress } from "./use-deal-address";
import { useDrag, type Drag } from "./use-drag";

type Move = { deal: DealCard; from: Spot; to: Spot; place: DealPlace };

export function Board({
  deals: { filters, filtered, clearAll },
  canAdd,
  judge,
  dialogOpen,
  filtering,
  onMove,
  onEnding,
}: {
  deals: DealAddress;
  canAdd: boolean;
  judge: (from: Stage, to: Stage) => Passage;
  dialogOpen: boolean;
  filtering: boolean;
  onMove: (deal: DealCard) => void;
  onEnding: (ending: Ending, deal: DealCard, to: Stage) => void;
}) {
  const instructionsId = useId();
  const areaRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<HTMLElement>(null);
  const waitingFocus = useRef<{ id: string; stageId: string } | null>(null);
  const [spoken, setSpoken] = useState({ text: "", turn: 0 });
  const [saving, setSaving] = useState<string[]>([]);
  const cache = useBoardCache(filters);
  const refresh = useRefreshDeals();
  const announce = (text: string) => setSpoken(({ turn }) => ({ text, turn: turn + 1 }));

  const { drag, overlayRef, lift, target, release, cancel, onPointerDown } = useDrag({
    viewRef,
    areaRef,
    locate: (id) => findSpot(cache.read() ?? [], id),
    onLift: ({ deal, from }) => {
      void cache.pause();
      announce(`Negócio de ${deal.customer.name} selecionado. ${nameOf(from.stageId)}, ${positionOf(from, from)}.`);
    },
    onRelease: finish,
    onCancel: putBack,
  });
  const quiet = drag === null && !dialogOpen && saving.length === 0;
  const query = useBoard(filters, { held: !quiet });
  const columns = query.data ?? [];
  const hidesAssignees = areAllOf(
    useCurrentUser().data?.id,
    columns.flatMap(({ deals }) => deals),
  );
  const total = columns.reduce((sum, column) => sum + column.total, 0);

  function stageOf(id: string) {
    return columns.find(({ stage }) => stage.id === id)?.stage;
  }

  function nameOf(id: string) {
    return stageOf(id)?.name ?? "";
  }

  function positionOf({ stageId, index }: Spot, from: Spot) {
    const count = columns.find(({ stage }) => stage.id === stageId)?.total ?? 0;
    return `posição ${index + 1} de ${stageId === from.stageId ? count : count + 1}`;
  }

  function passageTo(stageId: string, from: Spot): Passage {
    const [source, destination] = [stageOf(from.stageId), stageOf(stageId)];
    return source && destination ? judge(source, destination) : { kind: "refused", reason: "" };
  }

  const { mutate } = useMutation({
    networkMode: "always",
    mutationFn: ({ deal, place }: Move) => placeDeal(deal, place),
    onMutate: async ({ deal, to }) => {
      await cache.pause();
      waitingFocus.current = { id: deal.id, stageId: to.stageId };
      cache.change((shown) => moveCard(shown, deal.id, to));
    },
    onSuccess: ({ id, version }) =>
      cache.change((shown) =>
        shown.map((column) => ({
          ...column,
          deals: column.deals.map((deal) => (deal.id === id ? { ...deal, version } : deal)),
        })),
      ),
    onError: async (error, { deal, from }) => {
      waitingFocus.current = { id: deal.id, stageId: from.stageId };
      cache.change((shown) => moveCard(shown, deal.id, from));
      if (isStale(error) || isRemoved(error)) await refresh();
      toast.error(moveFailureText(error));
    },
    onSettled: (_data, _error, { deal }) => setSaving((ids) => ids.filter((id) => id !== deal.id)),
  });

  const wasQuiet = useRef(true);
  useEffect(() => {
    if (quiet && !wasQuiet.current) void refresh();
    wasQuiet.current = quiet;
  });

  useEffect(() => {
    const wanted = waitingFocus.current;
    if (!wanted) return;
    waitingFocus.current = null;
    focusDeal(wanted.id, wanted.stageId, "handle");
  }, [query.data]);

  function putBack({ deal, from }: Drag) {
    announce(`Movimento cancelado. O cartão voltou para ${nameOf(from.stageId)}, posição ${from.index + 1}.`);
    focusDeal(deal.id, from.stageId, "handle");
  }

  function finish({ deal, from, target: to }: Drag) {
    const passage = passageTo(to.stageId, from);
    const stage = stageOf(to.stageId);
    if (passage.kind === "refused" || !stage) {
      putBack({ deal, from, target: to });
      if (passage.kind === "refused") toast.error(passage.reason);
      return;
    }
    if (passage.kind !== "move") {
      announce(`Solto em ${stage.name}. Confirme os dados para concluir.`);
      onEnding(passage.kind, deal, stage);
      return;
    }
    announce(`Negócio de ${deal.customer.name} movido para ${stage.name}, ${positionOf(to, from)}.`);
    if (sameSpot(from, to)) {
      focusDeal(deal.id, to.stageId, "handle");
      return;
    }
    setSaving((ids) => [...ids, deal.id]);
    mutate({ deal, from, to, place: toPlace(columns, deal.id, to) });
  }

  function step(held: Drag, key: string) {
    const { stageId, index } = held.target;
    if (key === "ArrowUp" || key === "ArrowDown") {
      if (passageTo(stageId, held.from).kind === "refused") return;
      const last = othersIn(columns, stageId, held.deal.id).length;
      const next = Math.min(Math.max(index + (key === "ArrowUp" ? -1 : 1), 0), last);
      const spot = { stageId, index: next };
      target(spot);
      const position = positionOf(spot, held.from);
      announce(`P${position.slice(1)}.`);
      return;
    }
    const current = columns.findIndex(({ stage }) => stage.id === stageId);
    const stage = columns[current + (key === "ArrowLeft" ? -1 : 1)]?.stage;
    if (!stage) return;
    const spot = stage.id === held.from.stageId ? held.from : { stageId: stage.id, index: 0 };
    target(spot);
    announce(
      passageTo(stage.id, held.from).kind === "refused"
        ? `${stage.name} não aceita este cartão.`
        : `${stage.name}, ${positionOf(spot, held.from)}.`,
    );
  }

  function isFree({ id }: DealCard) {
    const free = !saving.includes(id);
    if (!free) announce("O movimento anterior ainda está sendo salvo.");
    return free;
  }

  function onHandleKey(event: React.KeyboardEvent, deal: DealCard) {
    const { key } = event;
    const drops = key === " " || key === "Enter";
    if (!drag) {
      if (!drops) return;
      event.preventDefault();
      if (!event.repeat && isFree(deal)) lift(deal);
      return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    event.preventDefault();
    if (key === "Escape") cancel();
    if (key.startsWith("Arrow")) step(drag, key);
    if (drops && !event.repeat) release();
  }

  useEffect(() => {
    if (!drag || drag.overlay) return;
    const column = areaRef.current?.querySelector(`[data-stage="${drag.target.stageId}"]`);
    const spot =
      areaRef.current?.querySelector("[data-gap]") ?? column?.querySelector(`[data-deal="${drag.deal.id}"]`);
    for (const shown of spot ? [spot] : [column, column?.querySelector("h2")]) {
      shown?.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  }, [drag]);

  function retry() {
    viewRef.current?.focus();
    void query.refetch();
  }

  const nothing = query.data !== undefined && total === 0;
  return (
    <section
      ref={viewRef}
      tabIndex={-1}
      aria-label="Quadro de negócios"
      className="flex flex-col gap-3 lg:min-h-0 lg:flex-1"
    >
      <ResultMessage
        scope={JSON.stringify(filters)}
        text={query.data && !query.isPlaceholderData && !filtering ? resultText(total) : undefined}
      />
      <div aria-live="assertive" className="sr-only">
        <p key={spoken.turn}>{spoken.text}</p>
      </div>
      <p id={instructionsId} hidden>
        Pressione Espaço para pegar o cartão, use as setas para mover e Espaço de novo para soltar. Esc cancela.
      </p>
      {query.isPending && <LoadingBoard />}
      {query.isLoadingError && (
        <ErrorState
          description="Não foi possível carregar seus negócios."
          retrying={query.isFetching}
          onRetry={retry}
        />
      )}
      {query.isRefetchError && (
        <LoadFailure retrying={query.isFetching} onRetry={retry}>
          Não foi possível atualizar. Última atualização às {localDateTime(new Date(query.dataUpdatedAt)).time}.
        </LoadFailure>
      )}
      {nothing && filtered && <NothingFound onClear={() => void clearAll()} />}
      {query.data && (
        <>
          {filtered && !nothing && (
            <p className="text-sm text-muted-foreground">
              Com filtros ligados, a posição considera só os cartões visíveis.
            </p>
          )}
          <StageJump
            columns={columns}
            areaRef={areaRef}
            search={filtered ? JSON.stringify(filters) : ""}
            answered={!query.isPlaceholderData && !filtering}
          />
          <div
            ref={areaRef}
            aria-busy={query.isPlaceholderData}
            className={cn(
              "relative -mx-4 flex snap-x snap-mandatory scroll-px-4 items-start gap-3 overflow-x-auto px-4 pb-2 transition-opacity duration-150 md:-mx-6 md:snap-none md:scroll-px-6 md:px-6 lg:-mx-8 lg:min-h-0 lg:flex-1 lg:scroll-px-8 lg:px-8",
              query.isPlaceholderData && "opacity-60",
            )}
          >
            {columns.map((column, index) => (
              <BoardColumn
                key={column.stage.id}
                column={column}
                nextStage={columns[index + 1]?.stage}
                drag={drag}
                refused={drag !== null && passageTo(column.stage.id, drag.from).kind === "refused"}
                canAdd={canAdd}
                firstUse={nothing && !filtered && canAdd}
                cardProps={(deal) => ({
                  hidesAssignees,
                  held: drag?.deal.id === deal.id,
                  onMove: () => {
                    if (isFree(deal)) onMove(deal);
                  },
                  onPointerDown: (event) => {
                    if (!saving.includes(deal.id)) onPointerDown(event, deal);
                  },
                  handle: {
                    "aria-describedby": instructionsId,
                    onKeyDown: (event) => onHandleKey(event, deal),
                    onBlur: (event) => {
                      if (drag && !drag.overlay && document.activeElement !== event.currentTarget) cancel();
                    },
                  },
                })}
                onLoadMore={cache.loadMore}
                onCreated={async ({ id }) => {
                  await refresh();
                  const hidden = filtered && !findSpot(cache.read() ?? [], id);
                  if (hidden) {
                    toast.success("Negócio criado. Os filtros atuais escondem este cartão.", {
                      action: { label: "Limpar filtros", onClick: () => void clearAll() },
                    });
                  }
                  return { hidden };
                }}
              />
            ))}
          </div>
        </>
      )}
      {drag?.overlay && (
        <div
          ref={overlayRef}
          inert
          className="pointer-events-none fixed z-50"
          style={{ left: drag.overlay.left, top: drag.overlay.top, width: drag.overlay.width }}
        >
          <CardPreview
            deal={drag.deal}
            ended={!isOpenStage(stageOf(drag.from.stageId) ?? { kind: "open" })}
            hidesAssignees={hidesAssignees}
          />
        </div>
      )}
    </section>
  );
}

function stagesInView(area: HTMLElement) {
  const { left, right } = area.getBoundingClientRect();
  return [...area.querySelectorAll<HTMLElement>("[data-stage]")].flatMap((column) => {
    const box = column.getBoundingClientRect();
    return column.dataset.stage && box.left >= left - 1 && box.right <= right + 1 ? [column.dataset.stage] : [];
  });
}

function StageJump({
  columns,
  areaRef,
  search,
  answered,
}: {
  columns: Column[];
  areaRef: React.RefObject<HTMLElement | null>;
  // The filters that are on, empty without any.
  search: string;
  answered: boolean;
}) {
  const wide = useMediaQuery("(min-width: 1024px)");
  const [chosen, setChosen] = useState("");
  const [arrived, setArrived] = useState({ name: "", turn: 0 });
  const lastSearch = useRef("");
  const slid = useRef<{ from: string; to: string }>(undefined);
  const stageIds = columns.map(({ stage }) => stage.id);
  const current = stageIds.includes(chosen) ? chosen : (stageIds[0] ?? "");

  useEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    const follow = () => {
      const shown = stagesInView(area);
      setChosen((before) => (shown.length === 0 || shown.includes(before) ? before : (shown[0] ?? before)));
    };
    area.addEventListener("scroll", follow, { passive: true });
    return () => area.removeEventListener("scroll", follow);
  }, [areaRef]);

  // One stage at a time is in view here, and an empty one would look like a search that found nothing. Once for each
  // search: a card that moves later takes nobody anywhere.
  const slide = useEffectEvent(() => {
    const area = areaRef.current;
    if (!area || !answered || search === lastSearch.current) return;
    lastSearch.current = search;
    if (wide) return;
    const inView = stagesInView(area);
    const shown = inView.length > 0 ? inView : [current];
    // Who went to another stage by themselves meanwhile stays there.
    const before = slid.current && shown.includes(slid.current.to) ? slid.current.from : undefined;
    let to = before;
    if (search) {
      if (columns.some(({ stage, total }) => total > 0 && shown.includes(stage.id))) return;
      to = columns.find(({ total }) => total > 0)?.stage.id;
      if (!to) return;
    }
    slid.current = search && to ? { from: before ?? shown[0], to } : undefined;
    const column = [...area.querySelectorAll<HTMLElement>("[data-stage]")].find(({ dataset }) => dataset.stage === to);
    if (!to || !column || shown.includes(to)) return;
    const margin = parseFloat(getComputedStyle(area).scrollPaddingLeft) || 0;
    // Only to the side: the page stays where it is, with the search in sight.
    area.scrollBy({ left: column.getBoundingClientRect().left - area.getBoundingClientRect().left - margin });
    setChosen(to);
    setArrived(({ turn }) => ({ name: columns.find(({ stage }) => stage.id === to)?.stage.name ?? "", turn: turn + 1 }));
  });
  useEffect(() => slide(), [search, answered, columns]);

  return (
    <div className="lg:hidden">
      <FormField label="Etapa">
        {(control) => (
          <NativeSelect
            {...control}
            value={current}
            onChange={(event) => {
              setChosen(event.target.value);
              const heading = document.getElementById(stageHeadingId(event.target.value));
              heading?.closest("[data-stage]")?.scrollIntoView({ block: "nearest", inline: "start" });
            }}
          >
            {columns.map(({ stage, total }) => (
              <NativeSelectOption key={stage.id} value={stage.id}>
                {stage.name} ({total})
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      <div role="status" className="sr-only">
        {arrived.name && <p key={arrived.turn}>Mostrando a etapa {arrived.name}.</p>}
      </div>
    </div>
  );
}
