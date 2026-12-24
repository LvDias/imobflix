"use client";

import { ArrowRightLeft } from "lucide-react";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { MoveSheet, type MoveChoice } from "@/features/customers/shared/components/move-sheet";
import { isOpenStage, passage, type Ending, type Passage } from "@/features/customers/shared/components/stage-rules";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";
import { dealsPath, useBackToDeals } from "./back-to-deals";
import type { AskFirst } from "./description-section";
import { useFailureReport } from "./failure-report";
import { useCanClose } from "./property-section";

export type EndingRequest = { ending: Ending; deal: Deal; stage: Stage; onClose: (hasLeft?: boolean) => void; onLeft?: () => void };
export type EndingSheetType = React.ComponentType<EndingRequest>;

export function DealActions({
  deal,
  customer,
  stage,
  stages,
  EndingSheet,
  askFirst,
}: {
  deal: Deal;
  customer: string;
  stage: Stage;
  stages: Stage[];
  EndingSheet: EndingSheetType | undefined;
  askFirst: AskFirst;
}) {
  const canClose = useCanClose();
  const { place } = useDealWrites(deal.id);
  const report = useFailureReport(deal.id);
  const { leave } = useBackToDeals();
  const groupRef = useRef<HTMLDivElement>(null);
  const moveRef = useRef<HTMLButtonElement>(null);
  const opener = useRef<HTMLElement>(null);
  const [moving, setMoving] = useState<{ deal: Deal; stage: Stage }>();
  const [ending, setEnding] = useState<Omit<EndingRequest, "onClose" | "onLeft">>();
  const closedStage = stages.find(({ kind }) => kind === "closed");
  const lastOpenStage = stages.filter(isOpenStage).at(-1);

  function judge(from: Stage, to: Stage): Passage {
    const result = passage(from, to, canClose);
    if (result.kind === "move" || result.kind === "refused" || EndingSheet) return result;
    return { kind: "refused", reason: `${to.name} não aceita este cartão.` };
  }

  function start(ending: Ending, to: Stage, button: HTMLElement | null) {
    const open = () => {
      opener.current = button;
      setEnding({ ending, deal, stage: to });
    };
    const leaves = deal.hold?.customer_leaves || (ending === "lose" && deal.hold?.deal_leaves);
    if (leaves && askFirst.current) askFirst.current(open);
    else open();
  }

  async function move(from: { deal: Deal; stage: Stage }, { stage: to, place: position }: MoveChoice) {
    const result = judge(from.stage, to);
    if (result.kind === "refused") return;
    if (result.kind !== "move") {
      start(result.kind, to, moveRef.current);
      return;
    }
    try {
      await place(from.deal.version, { stage_id: to.id, place: position });
    } catch (error) {
      if (!(error instanceof ApiError) || ![404, 409].includes(error.status)) throw error;
      await report(error);
      return;
    }
    toast.success(`Negócio de ${customer} movido para ${to.name}.`);
  }

  const focusBack = () => {
    const target = opener.current?.isConnected ? opener.current : groupRef.current?.querySelector("button");
    (target ?? document.querySelector("h1"))?.focus();
  };

  return (
    <div ref={groupRef} className="flex flex-wrap gap-2">
      {EndingSheet && stage.kind === "closed" && canClose && lastOpenStage && (
        <Button className="h-11 md:h-9" onClick={(event) => start("reopen", lastOpenStage, event.currentTarget)}>
          Reabrir
        </Button>
      )}
      {EndingSheet && isOpenStage(stage) && canClose && closedStage && (
        <Button className="h-11 md:h-9" onClick={(event) => start("close", closedStage, event.currentTarget)}>
          Fechar negócio
        </Button>
      )}
      {stage.kind !== "closed" && (
        <Button
          ref={moveRef}
          variant="outline"
          className="h-11 md:h-9"
          onClick={() => setMoving({ deal, stage })}
        >
          <ArrowRightLeft aria-hidden />
          Mover para
        </Button>
      )}
      {moving && (
        <MoveSheet
          customer={customer}
          current={moving.stage}
          stages={stages.filter((to) => judge(moving.stage, to).kind !== "refused")}
          onMove={(choice) => move(moving, choice)}
          onClose={() => setMoving(undefined)}
          onCloseAutoFocus={() => (moveRef.current ?? document.querySelector("h1"))?.focus()}
        />
      )}
      {EndingSheet && ending && (
        <EndingSheet
          {...ending}
          onClose={(hasLeft) => {
            setEnding(undefined);
            if (hasLeft) leave();
            else requestAnimationFrame(focusBack);
          }}
          onLeft={() => {
            if (window.location.pathname === `${dealsPath}/${deal.id}`) leave();
          }}
        />
      )}
    </div>
  );
}
