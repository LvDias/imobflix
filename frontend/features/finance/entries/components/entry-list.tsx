"use client";

import { Check } from "lucide-react";
import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import { entryGroups } from "../../shared/amounts";
import type { Entry } from "../../shared/api/entry-invoice";
import { EntryAmount } from "../../shared/components/entry-amount";
import { entryStatuses } from "../../shared/statuses";
import { shownDate } from "../../shared/periods";
import type { EntryList as List } from "../api/entries";
import { groupNames, marksOf } from "../options";
import type { ShowFrom } from "./entry-sheets";

const canSettle = ({ status, card, is_linked, has_hidden_side }: Entry) =>
  status === "pending" && !card && !is_linked && !has_hidden_side;

// Settled is what is usual: only who hears the list is told.
function EntryStatus({ status }: Pick<Entry, "status">) {
  if (status === "settled") return <span className="sr-only">{entryStatuses.settled.label}</span>;
  return <StatusBadge status={entryStatuses[status]} />;
}

export function EntryTotals({ totals, hasCancelled }: { totals: List["totals"]; hasCancelled: boolean }) {
  const groups = groupNames.filter((group) => totals[group] > 0);
  return (
    <div className="space-y-2">
      {groups.length > 0 && (
        <dl className="flex flex-wrap gap-x-4 gap-y-3 rounded-xl border bg-card p-4 text-sm md:gap-x-8">
          {groups.map((group) => (
            <div key={group} className="grow basis-[calc(50%-0.5rem)] md:grow-0 md:basis-auto">
              <dt className="text-muted-foreground">{entryGroups[group].plural}</dt>
              <dd className="text-base font-semibold">
                <Money cents={totals[group]} sign={entryGroups[group].sign} />
              </dd>
            </div>
          ))}
        </dl>
      )}
      {hasCancelled && (
        <p className="text-sm text-muted-foreground">Cancelados aparecem na lista, mas não somam.</p>
      )}
    </div>
  );
}

type Props = { entries: Entry[]; showFrom: ShowFrom };

export function EntryList(props: Props & { caption: string }) {
  const wide = useMediaQuery("(min-width: 768px)");
  return wide ? <EntryTable {...props} /> : <EntryRows {...props} />;
}

function EntryButton({ entry, showFrom }: { entry: Entry; showFrom: ShowFrom }) {
  return (
    <Button
      variant="link"
      className="h-auto min-h-11 max-w-full min-w-0 shrink justify-start px-0 py-1 text-left text-base whitespace-normal underline md:min-h-9 md:text-sm"
      onClick={(event) => showFrom(event.currentTarget, { kind: "entry", entry })}
    >
      <span className={cn("line-clamp-2 wrap-anywhere", entry.status === "cancelled" && "line-through")}>
        {entry.description}
      </span>
    </Button>
  );
}

function Marks({ entry }: { entry: Entry }) {
  const marks = marksOf(entry);
  return marks.length > 0 && <span className="text-xs text-muted-foreground">{marks.join(" · ")}</span>;
}

const sourceName = ({ account, card }: Entry) => (card ?? account)?.name;

function EntryRows({ entries, showFrom }: Props) {
  return (
    <ul className="divide-y rounded-xl border bg-card">
      {entries.map((entry) => (
        <li key={entry.id} className="px-4 py-2">
          <div className="flex items-center justify-between gap-3 large-text:flex-wrap">
            <EntryButton entry={entry} showFrom={showFrom} />
            <EntryAmount entry={entry} />
          </div>
          <div className="flex items-center justify-between gap-x-3 gap-y-1 large-text:flex-wrap">
            <p className="min-w-0 text-sm wrap-anywhere text-muted-foreground tabular-nums">
              {[
                canSettle(entry) && entryStatuses.pending.label,
                shownDate(entry.date).slice(0, 5),
                entry.category.name,
                sourceName(entry),
                ...marksOf(entry),
              ]
                .filter(Boolean)
                .join(" · ")}
            </p>
            {canSettle(entry) ? (
              <Button
                variant="link"
                className="h-11 px-0 underline"
                aria-label={`Marcar como efetivado: ${entry.description}`}
                onClick={(event) => showFrom(event.currentTarget, { kind: "settle", entry })}
              >
                Marcar como efetivado
              </Button>
            ) : (
              <EntryStatus status={entry.status} />
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}

function EntryTable({ entries, showFrom, caption }: Props & { caption: string }) {
  return (
    <div className="rounded-xl border bg-card">
      <Table>
        <TableCaption className="sr-only">{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="pl-4">Data</TableHead>
            <TableHead>Descrição</TableHead>
            <TableHead>Categoria</TableHead>
            <TableHead className="max-xl:hidden">Conta ou cartão</TableHead>
            <TableHead>Situação</TableHead>
            <TableHead className="text-right">Valor</TableHead>
            <TableHead className="pr-4">
              <span className="sr-only">Ações</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {entries.map((entry) => (
            <EntryLine key={entry.id} entry={entry} showFrom={showFrom} />
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function EntryLine({ entry, showFrom }: { entry: Entry; showFrom: ShowFrom }) {
  const { icon: Icon, label } = entryGroups[entry.group];
  return (
    <TableRow>
      <TableCell className="pl-4 tabular-nums">{shownDate(entry.date)}</TableCell>
      <TableCell className="min-w-36 whitespace-normal">
        <div className="flex flex-wrap items-center gap-x-2">
          <EntryButton entry={entry} showFrom={showFrom} />
          <Marks entry={entry} />
          {sourceName(entry) && (
            <span className="basis-full text-xs wrap-anywhere text-muted-foreground xl:hidden">{sourceName(entry)}</span>
          )}
        </div>
      </TableCell>
      <TableCell className="min-w-28 whitespace-normal">
        <div className="flex gap-1.5">
          <Icon className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
          <span className="wrap-anywhere">
            <span className="sr-only">{label}: </span>
            {entry.category.name}
            {entry.subcategory && <span className="block text-muted-foreground">{entry.subcategory.name}</span>}
          </span>
        </div>
      </TableCell>
      <TableCell className="min-w-24 wrap-anywhere whitespace-normal max-xl:hidden">{sourceName(entry) ?? "Sem conta"}</TableCell>
      <TableCell>
        <EntryStatus status={entry.status} />
      </TableCell>
      <TableCell className="text-right">
        <EntryAmount entry={entry} />
      </TableCell>
      <TableCell className="py-0 pr-4 pl-0 text-right">
        {canSettle(entry) && (
          <Button
            variant="ghost"
            size="icon"
            title="Marcar como efetivado"
            aria-label={`Marcar como efetivado: ${entry.description}`}
            onClick={(event) => showFrom(event.currentTarget, { kind: "settle", entry })}
          >
            <Check aria-hidden />
          </Button>
        )}
      </TableCell>
    </TableRow>
  );
}
