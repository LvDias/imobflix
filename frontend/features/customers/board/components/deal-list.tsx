"use client";

import { cn } from "cn";
import { KanbanSquare } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { Money } from "@/components/shared/money-text";
import { Pagination } from "@/components/shared/pagination";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Stage } from "@/features/customers/shared/api/use-stages";
import { formatDay, localDateTime } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import { ResultMessage } from "@/features/customers/shared/components/result-message";
import { isOpenStage } from "@/features/customers/shared/components/stage-rules";
import { useCurrentUser } from "@/lib/session";
import { dealsPerPage, useDealList, type DealCard as Deal } from "../api/use-deals";
import { DealCard, MoveButton } from "./deal-card";
import { areAllOf, Highlights, NextAction, Outcome } from "./deal-details";
import { SortChoice } from "./deal-filters";
import { listHeadingId } from "./focus-deal";
import { NothingFound, resultText } from "./nothing-found";
import type { DealAddress } from "./use-deal-address";

const pinned = "sticky right-0 bg-card before:absolute before:inset-y-0 before:left-0 before:w-px before:bg-border";
// With it, the table scrolls to the side in a laptop. "Ordenar por" says the order, and "Parado" who was forgotten.
const onlyWide = "max-2xl:hidden";
const missing = <span className="text-muted-foreground">Não informado</span>;

export function DealList({
  deals,
  filtering,
  onMove,
  onNew,
}: {
  deals: DealAddress;
  filtering: boolean;
  onMove: (deal: Deal) => void;
  onNew?: (event: React.MouseEvent<HTMLButtonElement>) => void;
}) {
  const { address, setAddress, filters, filtered, clearAll, options } = deals;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const page = address.pagina;
  const me = useCurrentUser().data?.id;
  const query = useDealList(filters, { stage_id: address.etapa ?? undefined, sort: address.ordem, page });
  const hidesAssignees = areAllOf(me, query.data?.data ?? []);
  const total = query.data?.meta.total;
  const totalPages = Math.max(1, Math.ceil((total ?? 0) / dealsPerPage));
  const stages = new Map(options.stages?.map((stage) => [stage.id, stage]));

  function goTo(next: number) {
    void setAddress({ pagina: next === 1 ? null : next }, { history: "push" });
    headingRef.current?.focus();
  }

  function retry() {
    headingRef.current?.focus();
    void query.refetch();
  }

  return (
    <section className="space-y-4">
      <h2 id={listHeadingId} ref={headingRef} tabIndex={-1} className="sr-only">
        Lista de negócios
      </h2>
      <ResultMessage
        scope={JSON.stringify([filters, address.etapa])}
        text={total === undefined || query.isPlaceholderData || filtering ? undefined : resultText(total)}
      />
      <SortChoice deals={deals} />
      {query.isPending && <LoadingRows rows={10} />}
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
      {total === 0 && filtered && <NothingFound onClear={() => void clearAll()} />}
      {total === 0 && !filtered && (
        <EmptyState
          icon={KanbanSquare}
          title="Nenhum negócio ainda"
          description={onNew && "Adicione o primeiro com nome e WhatsApp."}
          action={
            onNew && (
              <Button variant="outline" className="h-11 md:h-9" onClick={onNew}>
                Novo negócio
              </Button>
            )
          }
        />
      )}
      {query.data?.data.length === 0 && total !== 0 && (
        <EmptyState
          icon={KanbanSquare}
          title="Esta página não existe"
          description="A lista tem menos páginas do que o endereço pede."
          action={
            <Button variant="outline" className="h-11 md:h-9" onClick={() => goTo(1)}>
              Ir para a primeira página
            </Button>
          }
        />
      )}
      {query.data && total !== undefined && query.data.data.length > 0 && (
        <div
          aria-busy={query.isPlaceholderData}
          className={cn("space-y-4 transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
        >
          <DealTable
            deals={query.data.data}
            stages={stages}
            caption={`Negócios, página ${page} de ${totalPages}`}
            hidesAssignees={hidesAssignees}
            onMove={onMove}
          />
          <ul className="space-y-3 md:hidden">
            {query.data.data.map((deal) => {
              const stage = stages.get(deal.stage_id);
              return (
                <DealCard
                  key={deal.id}
                  deal={deal}
                  ended={stage !== undefined && !isOpenStage(stage)}
                  hidesAssignees={hidesAssignees}
                  badge={
                    stage && (
                      <Badge variant="secondary" className="max-w-full shrink">
                        <span className="truncate large-text:whitespace-normal">{stage.name}</span>
                      </Badge>
                    )
                  }
                  onMove={onMove}
                />
              );
            })}
          </ul>
          {total > dealsPerPage && (
            <Pagination page={page} totalPages={totalPages} total={total} onPageChange={goTo} />
          )}
        </div>
      )}
    </section>
  );
}

function DealTable({
  deals,
  stages,
  caption,
  hidesAssignees,
  onMove,
}: {
  deals: Deal[];
  stages: Map<string, Stage>;
  caption: string;
  hidesAssignees: boolean;
  onMove: (deal: Deal) => void;
}) {
  return (
    <Card className="hidden overflow-hidden py-0 md:block">
      <Table>
        <TableCaption className="sr-only">{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>Cliente</TableHead>
            <TableHead>Imóvel</TableHead>
            <TableHead>Etapa</TableHead>
            <TableHead className="text-right">Valor</TableHead>
            <TableHead>Próxima ação</TableHead>
            <TableHead>Prazo</TableHead>
            {!hidesAssignees && <TableHead>Responsáveis</TableHead>}
            <TableHead className={onlyWide}>Última mudança</TableHead>
            <TableHead className={pinned}>
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {deals.map((deal) => {
            const { id, customer, property_title, value_cents, due_on, assignees, updated_at } = deal;
            const stage = stages.get(deal.stage_id);
            const changed = localDateTime(updated_at);
            return (
              <TableRow key={id} data-deal={id}>
                <TableCell className="min-w-44 whitespace-normal">
                  <Link href={`/negocios/${id}`} className="line-clamp-2 text-primary underline wrap-anywhere">
                    {customer.name}
                  </Link>
                  <Highlights deal={deal} />
                </TableCell>
                <TableCell className="min-w-40 whitespace-normal">
                  <span className="line-clamp-2 wrap-anywhere">{property_title || missing}</span>
                </TableCell>
                <TableCell className="min-w-28 whitespace-normal wrap-anywhere">{stage?.name}</TableCell>
                <TableCell className="text-right">
                  {typeof value_cents === "number" ? <Money cents={value_cents} /> : missing}
                </TableCell>
                <TableCell className="min-w-40 whitespace-normal">
                  {!stage || isOpenStage(stage) ? <NextAction action={deal.next_action} /> : <Outcome deal={deal} />}
                </TableCell>
                <TableCell className="tabular-nums">
                  {due_on ? <time dateTime={due_on}>{formatDay(due_on)}</time> : missing}
                </TableCell>
                {!hidesAssignees && (
                  <TableCell className="min-w-32 whitespace-normal wrap-anywhere">
                    {assignees.map(({ name }) => name).join(", ") || (
                      <span className="text-muted-foreground">Sem responsável</span>
                    )}
                  </TableCell>
                )}
                <TableCell className={cn("tabular-nums", onlyWide)}>
                  <time dateTime={updated_at}>
                    {formatDay(changed.date)} {changed.time}
                  </time>
                </TableCell>
                <TableCell className={pinned}>
                  <MoveButton deal={deal} onMove={onMove} />
                </TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
    </Card>
  );
}
