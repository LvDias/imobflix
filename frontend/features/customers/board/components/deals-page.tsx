"use client";

import { cn } from "cn";
import { CalendarDays, KanbanSquare, List, Plus, Settings2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet, isUnconfirmed } from "@/components/shared/form-sheet";
import { PageHeader } from "@/components/shared/page-header";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { placeDeal } from "@/features/customers/shared/api/place-deal";
import { useStages, type Stage } from "@/features/customers/shared/api/use-stages";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { MoveSheet, type MoveChoice } from "@/features/customers/shared/components/move-sheet";
import { isRental } from "@/features/customers/shared/components/history-text";
import { passage, type Ending, type Passage } from "@/features/customers/shared/components/stage-rules";
import { useRequestedSheet } from "@/features/customers/shared/components/use-requested-sheet";
import { useCurrentUser } from "@/lib/session";
import { useChangedCustomer } from "../api/use-changed-customer";
import { useContactName, useRefreshDeals, type DealCard } from "../api/use-deals";
import { Board } from "./board";
import { DealFilters } from "./deal-filters";
import { DealList } from "./deal-list";
import { focusDeal } from "./focus-deal";
import { isRemoved, isStale, moveFailureText } from "./move-failure";
import { NewDealForm } from "./new-deal-form";
import { useDealAddress } from "./use-deal-address";

type Asked = { ending: Ending; deal: DealCard; stage: Stage };
export type EndingRequest = Asked & { open: boolean; onOpenChange: (open: boolean) => void; onClose: () => void };

// "Tentar novamente" leaves the sheet while it loads.
const focusSheetTitle = () => shownElement("[data-slot=sheet-title]")?.focus();

export function DealsPage({ EndingSheet }: { EndingSheet?: React.ComponentType<EndingRequest> }) {
  const deals = useDealAddress();
  const { address, setAddress, rentals, showsList } = deals;
  const { data: user } = useCurrentUser();
  const router = useRouter();
  const moving = useRequestedSheet<DealCard>();
  const picked = moving.request;
  const ending = useRequestedSheet<Asked>();
  const [filtering, setFiltering] = useState(false);
  const landing = useRef("");
  const searchRef = useRef<HTMLInputElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const openerRef = useRef<HTMLElement>(null);
  const customer = useContactName(address.novo && address.cliente);
  const refresh = useRefreshDeals();
  const stagesQuery = useStages();
  const stages = stagesQuery.data ?? [];
  const pickedStage = stages.find(({ id }) => id === picked?.stage_id);
  // Turned off, the rental funnel keeps the deals it has, and takes no other.
  const canAdd = !rentals || Boolean(user?.rent_funnel_enabled);
  const rentStage = rentals ? stages.find((stage) => isRental(stage) && stage.kind === "new") : undefined;
  // Without the stage, the deal would enter the funnel of sales.
  const lacksStage = rentals && !rentStage;
  const canClose = Boolean(user?.workspace?.permissions.includes("deal:close"));
  const canEditStages = user?.workspace?.permissions.includes("workspace:write");

  function judge(from: Stage, to: Stage): Passage {
    const result = passage(from, to, canClose);
    if (result.kind === "move" || result.kind === "refused" || EndingSheet) return result;
    return { kind: "refused", reason: `${to.name} não aceita este cartão.` };
  }

  async function move(deal: DealCard, from: Stage, { stage, place }: MoveChoice) {
    const result = judge(from, stage);
    if (result.kind === "refused") return;
    if (result.kind !== "move") {
      ending.show({ ending: result.kind, deal, stage });
      return;
    }
    landing.current = stage.id;
    try {
      await placeDeal(deal, { stage_id: stage.id, place });
    } catch (error) {
      landing.current = deal.stage_id;
      if (!isStale(error) && !isRemoved(error)) {
        // It may have been moved: whoever checks the stage must see it.
        if (error instanceof Error && isUnconfirmed(error)) void refresh();
        throw error;
      }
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
    landing.current = deal.stage_id;
    moving.show(deal);
    if (!stages.some(({ id }) => id === deal.stage_id)) void stagesQuery.refetch();
  }

  const asked = ending.request;
  // Closing reads the deal, with all of its participants, and looks for the change by itself.
  const endingFromCard = ending.open && asked?.ending !== "close" ? asked?.deal : undefined;
  useChangedCustomer(moving.open ? picked : endingFromCard, () => {
    moving.onOpenChange(false);
    ending.onOpenChange(false);
  });
  const dialogOpen = moving.open || ending.open || address.novo !== null;

  return (
    <div
      data-full-width
      className={cn("flex flex-col gap-6", !showsList && "lg:h-[calc(100dvh-3rem)] lg:min-h-[36rem] lg:gap-4")}
    >
      <PageHeader
        title="Negócios"
        actions={
          <div className="flex flex-wrap gap-2">
            {deals.hasRentals && (
              <nav aria-label="Funil" className="flex large-text:flex-wrap">
                <ViewLink href={deals.salesLink} active={!rentals}>
                  Vendas
                </ViewLink>
                <ViewLink href={deals.rentalsLink} active={rentals}>
                  Aluguel
                </ViewLink>
              </nav>
            )}
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href="/agenda">
                <CalendarDays aria-hidden />
                Agenda
              </Link>
            </Button>
            {canAdd && (
              <Button ref={newRef} className="h-11 md:h-9" onClick={openNew}>
                <Plus aria-hidden />
                Novo negócio
              </Button>
            )}
            {canEditStages && (
              <Button asChild variant="outline" className="h-11 md:h-9">
                <Link href={`/configuracoes/funil#${rentals ? "etapas-de-aluguel" : "etapas"}`}>
                  <Settings2 aria-hidden />
                  Editar etapas
                </Link>
              </Button>
            )}
          </div>
        }
      />
      <div className="flex flex-col gap-3 lg:flex-row lg:items-start lg:max-xl:flex-wrap">
        <div className="min-w-0 flex-1 lg:max-xl:contents">
          <DealFilters deals={deals} searchRef={searchRef} open={filtering} onOpenChange={setFiltering} />
        </div>
        <nav aria-label="Ver negócios em" className="flex lg:mt-7 large-text:flex-wrap">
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
        <DealList key={String(rentals)} deals={deals} filtering={filtering} onMove={onMove} onNew={canAdd ? openNew : undefined} />
      ) : (
        <Board
          key={String(rentals)}
          deals={deals}
          canAdd={canAdd}
          judge={judge}
          dialogOpen={dialogOpen}
          filtering={filtering}
          onMove={onMove}
          onEnding={(kind, deal, stage) => ending.show({ ending: kind, deal, stage })}
        />
      )}
      {picked && (
        <MoveSheet
          key={`move-${moving.turn}`}
          open={moving.open}
          onOpenChange={moving.onOpenChange}
          customer={picked.customer.name}
          current={pickedStage}
          waiting={
            stagesQuery.isFetching && !stagesQuery.isError ? (
              <LoadingRows />
            ) : (
              <LoadFailure
                retrying={stagesQuery.isFetching}
                onRetry={() => {
                  focusSheetTitle();
                  void stagesQuery.refetch();
                }}
              >
                Não foi possível carregar as etapas.
              </LoadFailure>
            )
          }
          stages={stages.filter((stage) => pickedStage && judge(pickedStage, stage).kind !== "refused")}
          onMove={async (choice) => pickedStage && move(picked, pickedStage, choice)}
          onClose={moving.clear}
          onCloseAutoFocus={() => focusDeal(picked.id, landing.current, "mover")}
        />
      )}
      {EndingSheet && asked && (
        <EndingSheet
          key={`end-${ending.turn}`}
          {...asked}
          open={ending.open}
          onOpenChange={ending.onOpenChange}
          onClose={() => {
            ending.clear();
            focusDeal(asked.deal.id, asked.deal.stage_id, "mover");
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
        {(customer.isLoading || (lacksStage && !stagesQuery.isError)) && <LoadingRows />}
        {lacksStage && stagesQuery.isError && (
          <LoadFailure
            retrying={stagesQuery.isFetching}
            onRetry={() => {
              focusSheetTitle();
              void stagesQuery.refetch();
            }}
          >
            Não foi possível carregar as etapas.
          </LoadFailure>
        )}
        {customer.isError && !customer.isFetching && (
          <LoadFailure
            onRetry={() => {
              focusSheetTitle();
              void customer.refetch();
            }}
          >
            Não foi possível carregar o cliente.
          </LoadFailure>
        )}
        {/* Reading the customer again keeps the form, with what was typed. */}
        {!lacksStage && (!customer.isLoading || customer.errorUpdateCount > 0) && (
          <NewDealForm
            customer={customer.data ?? null}
            rentStage={rentStage}
            onCreated={async ({ id }, isFirst) => {
              // First the address: going back leads to the board, and not to the form.
              await setAddress({ novo: null, cliente: null });
              if (isFirst) router.push(`/negocios/${id}`);
            }}
            onOpen={(id) => router.push(`/negocios/${id}`)}
            onClose={() => void setAddress({ novo: null, cliente: null })}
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
      className={cn(
        "h-11 flex-1 first:rounded-r-none last:rounded-l-none md:h-9 lg:flex-none",
        active && "border border-primary bg-accent text-accent-foreground hover:bg-accent",
      )}
    >
      <Link {...props} scroll={false} aria-current={active ? "true" : undefined} />
    </Button>
  );
}
