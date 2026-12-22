"use client";

import { cn } from "cn";
import { CalendarDays, KanbanSquare, List, Plus } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { placeDeal } from "@/features/customers/shared/api/place-deal";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MoveSheet, type MoveChoice } from "@/features/customers/shared/components/move-sheet";
import { passage, type Ending, type Passage } from "@/features/customers/shared/components/stage-rules";
import { useCurrentUser } from "@/lib/session";
import { useContactName, useRefreshDeals, type DealCard } from "../api/use-deals";
import { Board } from "./board";
import { DealFilters } from "./deal-filters";
import { DealList } from "./deal-list";
import { focusDeal } from "./focus-deal";
import { isRemoved, isStale, moveFailureText } from "./move-failure";
import { NewDealForm } from "./new-deal-form";
import { useDealAddress } from "./use-deal-address";

export type EndingRequest = { ending: Ending; deal: DealCard; stage: Stage; onClose: () => void };

export function DealsPage({ EndingSheet }: { EndingSheet?: React.ComponentType<EndingRequest> }) {
  const deals = useDealAddress();
  const { address, setAddress, options, showsList } = deals;
  const { data: user } = useCurrentUser();
  const [picked, setPicked] = useState<{ deal: DealCard; stage: Stage }>();
  const [ending, setEnding] = useState<Omit<EndingRequest, "onClose">>();
  const [filtering, setFiltering] = useState(false);
  const landing = useRef("");
  const searchRef = useRef<HTMLInputElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const openerRef = useRef<HTMLElement>(null);
  const customer = useContactName(address.novo && address.cliente);
  const refresh = useRefreshDeals();
  const stages = options.stages ?? [];
  const canClose = Boolean(user?.workspace?.permissions.includes("deal:close"));

  function judge(from: Stage, to: Stage): Passage {
    const result = passage(from, to, canClose);
    if (result.kind === "move" || result.kind === "refused" || EndingSheet) return result;
    return { kind: "refused", reason: `${to.name} não aceita este cartão.` };
  }

  function startEnding(deal: DealCard, stage: Stage) {
    const from = stages.find(({ id }) => id === deal.stage_id);
    const result = from && judge(from, stage);
    if (result && result.kind !== "move" && result.kind !== "refused") setEnding({ ending: result.kind, deal, stage });
  }

  async function move({ deal, stage: from }: { deal: DealCard; stage: Stage }, { stage, place }: MoveChoice) {
    if (judge(from, stage).kind !== "move") {
      startEnding(deal, stage);
      return;
    }
    landing.current = stage.id;
    try {
      await placeDeal(deal, { stage_id: stage.id, place });
    } catch (error) {
      landing.current = deal.stage_id;
      if (!isStale(error) && !isRemoved(error)) throw error instanceof Error ? new Error(moveFailureText(error)) : error;
      await refresh();
      if (error instanceof Error) toast.error(moveFailureText(error));
      return;
    }
    await refresh();
    toast.success(`Negócio de ${deal.customer.name} movido para ${stage.name}.`);
  }

  function openNew(event: React.MouseEvent<HTMLButtonElement>) {
    openerRef.current = event.currentTarget;
    void setAddress({ novo: "1" });
  }

  function onMove(deal: DealCard) {
    const stage = stages.find(({ id }) => id === deal.stage_id);
    landing.current = deal.stage_id;
    if (stage) setPicked({ deal, stage });
  }

  const dialogOpen = picked !== undefined || ending !== undefined || address.novo !== null;

  return (
    <div
      data-full-width
      className={cn("flex flex-col gap-6", !showsList && "lg:h-[calc(100dvh-3rem)] lg:min-h-[36rem] lg:gap-4")}
    >
      <PageHeader
        title="Negócios"
        actions={
          <div className="flex flex-wrap gap-2">
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/agenda">
                <CalendarDays aria-hidden />
                Agenda
              </Link>
            </Button>
            <Button ref={newRef} className="h-11 md:h-9" onClick={openNew}>
              <Plus aria-hidden />
              Novo negócio
            </Button>
          </div>
        }
      />
      <div className="flex flex-col gap-3 lg:flex-row lg:items-start lg:max-xl:flex-wrap">
        <div className="min-w-0 flex-1 lg:max-xl:contents">
          <DealFilters deals={deals} searchRef={searchRef} open={filtering} onOpenChange={setFiltering} />
        </div>
        <nav aria-label="Ver negócios em" className="flex lg:mt-7">
          <ViewLink href={deals.boardLink} active={!showsList}>
            <KanbanSquare aria-hidden />
            Quadro
          </ViewLink>
          <ViewLink href={deals.listLink} active={showsList}>
            <List aria-hidden />
            Lista
          </ViewLink>
        </nav>
      </div>
      {showsList ? (
        <DealList deals={deals} filtering={filtering} onMove={onMove} onNew={openNew} />
      ) : (
        <Board
          deals={deals}
          judge={judge}
          dialogOpen={dialogOpen}
          filtering={filtering}
          onMove={onMove}
          onEnding={startEnding}
        />
      )}
      {picked && (
        <MoveSheet
          key={picked.deal.id}
          customer={picked.deal.customer.name}
          current={picked.stage}
          stages={stages.filter((stage) => judge(picked.stage, stage).kind !== "refused")}
          onMove={(choice) => move(picked, choice)}
          onClose={() => setPicked(undefined)}
          onCloseAutoFocus={() => focusDeal(picked.deal.id, landing.current, "mover")}
        />
      )}
      {EndingSheet && ending && (
        <EndingSheet
          {...ending}
          onClose={() => {
            setEnding(undefined);
            focusDeal(ending.deal.id, ending.deal.stage_id, "mover");
          }}
        />
      )}
      <FormSheet
        title="Novo negócio"
        open={address.novo !== null}
        onOpenChange={() => void setAddress({ novo: null, cliente: null })}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const opener = openerRef.current?.isConnected ? openerRef.current : newRef.current;
          opener?.focus();
        }}
      >
        {customer.isLoading && <LoadingRows />}
        {customer.isError && !customer.isFetching && (
          <LoadFailure onRetry={() => void customer.refetch()}>Não foi possível carregar o cliente.</LoadFailure>
        )}
        {!customer.isLoading && (
          <NewDealForm
            key={customer.data?.id}
            customer={customer.data ?? null}
            onCreated={async () => {
              await refresh();
              toast.success("Negócio criado.");
              await setAddress({ novo: null, cliente: null });
            }}
          />
        )}
      </FormSheet>
    </div>
  );
}

function ViewLink({ active, ...props }: React.ComponentProps<typeof Link> & { active: boolean }) {
  return (
    <Button
      asChild
      variant={active ? "secondary" : "outline"}
      className="h-11 flex-1 first:rounded-r-none last:rounded-l-none md:h-9 lg:flex-none"
    >
      <Link {...props} scroll={false} aria-current={active ? "true" : undefined} />
    </Button>
  );
}
