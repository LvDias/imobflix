"use client";

import { useState } from "react";
import { focusNext, useAfterRedraw } from "@/components/shared/focus-next";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { LoadFailure } from "@/components/shared/load-failure";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { maxHighlights, useHighlights, useSiteWrites } from "../api/use-my-site";
import { saidFailure } from "./listings-section";

export type HighlightOrder = ReturnType<typeof useHighlightOrder>;

const doubt = "site-highlights";

export function useHighlightOrder(enabled: boolean) {
  const { data = [], isError, isFetching, isSuccess, refetch } = useHighlights(enabled);
  const { highlight } = useSiteWrites();
  const [isSending, setSending] = useState(false);
  const [said, setSaid] = useState("");

  async function save(ids: string[], text: string) {
    if (isSending || !isSuccess) return;
    setSending(true);
    setSaid("");
    try {
      await highlight(ids);
      dropDoubt(doubt);
      setSaid(text);
    } catch (error) {
      if (!saidDoubt(error, doubt, "os destaques mudaram", "confira a ordem antes de repetir")) saidFailure(error);
    } finally {
      setSending(false);
    }
  }

  const ids = data.map(({ property_id }) => property_id);
  const without = (id: string) => ids.filter((other) => other !== id);
  return {
    rows: enabled ? data : [],
    isReady: isSuccess && !isSending,
    hasFailed: isError,
    isReading: isFetching,
    reload: () => void refetch(),
    said,
    isFull: ids.length >= maxHighlights,
    has: (id: string) => ids.includes(id),
    add: (id: string) => save([...ids, id], "Imóvel em destaque."),
    drop: (id: string) => save(without(id), "Imóvel fora dos destaques."),
    move: (id: string, to: number) => save(without(id).toSpliced(to, 0, id), `Destaque movido para a posição ${to + 1} de ${ids.length}.`),
  };
}

// Without all of them, a new order would take out the ones that are missing.
export function HighlightsFailure({
  order: { hasFailed, isReading, reload },
  placeRef,
}: {
  order: HighlightOrder;
  // Where the focus waits: the button leaves with the failure.
  placeRef: React.RefObject<HTMLElement | null>;
}) {
  if (!hasFailed) return null;
  return (
    <LoadFailure
      retrying={isReading}
      onRetry={() => {
        placeRef.current?.focus();
        reload();
      }}
    >
      Não foi possível carregar os destaques.
    </LoadFailure>
  );
}

const action = "h-auto min-h-11 whitespace-normal aria-disabled:opacity-50 md:min-h-9";

export function Highlights({ order, headingRef }: { order: HighlightOrder; headingRef: React.RefObject<HTMLElement | null> }) {
  const afterRedraw = useAfterRedraw();
  const { isReady, rows, said } = order;

  async function act(id: string, label: string, change: () => Promise<void>) {
    await change();
    afterRedraw(() => {
      const row = shownElement(`[data-highlight="${id}"]`);
      const free = [...(row?.querySelectorAll<HTMLElement>('[data-move][aria-disabled="false"]') ?? [])];
      const button = free.find(({ dataset }) => dataset.move === label) ?? free[0];
      focusNext(row, button ?? row ?? headingRef.current);
    });
  }

  return (
    <>
      {rows.length > 0 && (
        <div className="space-y-2">
          <h3 className="text-sm font-semibold">Em destaque ({rows.length} de 6)</h3>
          <HighlightsFailure order={order} placeRef={headingRef} />
          <ol className="divide-y rounded-lg border text-sm">
            {rows.map(({ code, property_id: id, title }, index) => (
              <li key={id} data-highlight={id} tabIndex={-1} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                <span className="min-w-0 flex-[1_1_12rem] wrap-anywhere">
                  {index + 1}. {title}
                </span>
                <span className="flex flex-wrap gap-2">
                  {[
                    { label: "Antes", to: index - 1 },
                    { label: "Depois", to: index + 1 },
                  ].map(({ label, to }) => {
                    const isOff = !isReady || to < 0 || to >= rows.length;
                    return (
                      <Button
                        key={label}
                        variant="outline"
                        className={action}
                        data-move={label}
                        aria-label={`${label}: ${code}`}
                        aria-disabled={isOff}
                        onClick={() => {
                          if (!isOff) void act(id, label, () => order.move(id, to));
                        }}
                      >
                        {label}
                      </Button>
                    );
                  })}
                </span>
              </li>
            ))}
          </ol>
        </div>
      )}
      <p role="status" className="sr-only">
        {said}
      </p>
    </>
  );
}
