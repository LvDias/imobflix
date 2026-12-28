"use client";

import type { UseInfiniteQueryResult } from "@tanstack/react-query";
import {
  FileText,
  Globe,
  History,
  MapPin,
  MessageCircle,
  Phone,
  StickyNote,
  type LucideIcon,
} from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { failureText } from "@/components/shared/failure-text";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Button } from "@/components/ui/button";
import { recordKindLabels, type RecordKind } from "../schemas/activity";
import { ActivitySheet, type ActivityRecord, type SaveActivity } from "./activity-sheet";
import { formatDay, localDateTime, nearDay } from "./dates";
import { DealLink, type DealRef } from "./deal-link";
import { useRemovalLanding } from "@/components/shared/focus-next";
import { historyText, isRental, reais, type HistoryChange, type OfFunnel } from "./history-text";
import { LoadingRows } from "./loading-rows";
import { LoadMore } from "./load-more";
import { proposalState, proposalTitle, type ProposalState } from "./proposal-text";

type RecordEntry = ActivityRecord & {
  type: "record";
  version: number;
  can_edit: boolean;
  // Of one with a state, which is changed only in the block of the deal.
  proposal?: ProposalState | null;
};
type HistoryEntry = { type: "history"; occurred_at: string; change: HistoryChange };
type SiteFormEntry = { type: "site_form"; occurred_at: string; form_name: string; text?: string | null };

export type TimelineEntry = { id: string; author?: string | null; deal?: DealRef | null } & (
  | RecordEntry
  | HistoryEntry
  | SiteFormEntry
);
export type TimelinePlace = "contact" | "deal";

const recordIcons: Record<RecordKind, LucideIcon> = {
  call: Phone,
  message: MessageCircle,
  visit: MapPin,
  proposal: FileText,
  note: StickyNote,
};

const rowSelector = "[data-entry]";

function describe(
  entry: TimelineEntry,
  place: TimelinePlace,
  funnel: OfFunnel["funnel"],
): { Icon: LucideIcon; title: string; state?: string; text?: string | null } {
  if (entry.type === "history") return { Icon: History, title: historyText(entry.change, { funnel }) };
  if (entry.type === "site_form") {
    return { Icon: Globe, title: `Novo interesse pelo site: ${entry.form_name}`, text: entry.text };
  }
  const { kind, amount_cents, proposal, text } = entry;
  const Icon = recordIcons[kind];
  if (proposal) return { Icon, title: proposalTitle(proposal, amount_cents, isRental({ funnel })), state: proposalState(proposal), text };
  if (kind === "note") return { Icon, title: place === "deal" || entry.deal ? "Comentário" : "Anotação", text };
  const amount = kind === "proposal" && typeof amount_cents === "number" ? `: ${reais(amount_cents)}` : "";
  return { Icon, title: recordKindLabels[kind] + amount, text };
}

function byDay(entries: TimelineEntry[]) {
  const days = new Map<string, TimelineEntry[]>();
  for (const entry of new Map(entries.map((entry) => [entry.id, entry])).values()) {
    const { date } = localDateTime(entry.occurred_at);
    days.set(date, [...(days.get(date) ?? []), entry]);
  }
  return [...days];
}

export function Timeline({
  place,
  funnel,
  entries,
  query,
  headingRef,
  onSave,
  onRemove,
}: {
  place: TimelinePlace;
  // Of the deal, on its own page.
  funnel?: OfFunnel["funnel"];
  entries: TimelineEntry[] | undefined;
  query: Pick<
    UseInfiniteQueryResult<{ rows: TimelineEntry[] }>,
    | "isLoadingError"
    | "isFetching"
    | "refetch"
    | "hasNextPage"
    | "isFetchingNextPage"
    | "isFetchNextPageError"
    | "fetchNextPage"
  >;
  headingRef: React.RefObject<HTMLElement | null>;
  onSave: (id: string, activity: Parameters<SaveActivity>[0] & { version: number }) => Promise<unknown>;
  onRemove: (id: string, entry: TimelineEntry) => Promise<unknown>;
}) {
  const listId = useId();
  const listRef = useRef<HTMLDivElement>(null);
  const [editing, setEditing] = useState<RecordEntry & { id: string }>();
  const [reloads, setReloads] = useState(0);
  const [open, setOpen] = useState(false);
  const sheet = useRef(0);
  const rows = () => [...(listRef.current?.querySelectorAll<HTMLElement>(rowSelector) ?? [])];
  const rowOf = (id: string) => document.getElementById(`${listId}-${id}`);

  if (!entries) {
    if (!query.isLoadingError) return <LoadingRows />;
    return (
      <ErrorState
        description="Não foi possível carregar a linha do tempo."
        retrying={query.isFetching}
        onRetry={() => {
          headingRef.current?.focus();
          void query.refetch();
        }}
      />
    );
  }

  async function remove(entry: TimelineEntry, landingRef: React.RefObject<HTMLElement | null>) {
    const { id, occurred_at } = entry;
    const row = rowOf(id);
    if (!row) return;
    const all = rows();
    landingRef.current = all[all.indexOf(row) + 1] ?? headingRef.current;
    const key = `remove-${id}`;
    const day = formatDay(localDateTime(occurred_at).date);
    try {
      await answered(key, onRemove(id, entry));
    } catch (error) {
      if (saidDoubt(error, key, `o registro de ${day} foi removido`, "confira a linha do tempo antes de repetir")) return;
      if (error instanceof Error) toast.error(failureText(error));
      return;
    }
    toast.success("Registro removido.");
  }

  async function reload(id: string) {
    const asked = sheet.current;
    const { data } = await query.refetch({ throwOnError: true });
    if (sheet.current !== asked) return;
    const current = data?.rows.find((entry) => entry.id === id);
    if (current?.type !== "record" || !current.can_edit) {
      setOpen(false);
      toast.error("Este registro não pode mais ser editado.");
      return;
    }
    setEditing(current);
    setReloads((count) => count + 1);
  }

  return (
    <div ref={listRef} className="space-y-6">
      {entries.length === 0 && (
        <EmptyState
          icon={History}
          title="Nada registrado ainda"
          description="Ligações, visitas e mudanças aparecerão aqui."
        />
      )}
      {byDay(entries).map(([date, ofDay]) => (
        <section key={date} aria-labelledby={`${listId}-${date}`} className="space-y-3">
          <h3 id={`${listId}-${date}`} className="text-sm font-semibold tabular-nums">
            {nearDay(date)}
          </h3>
          <ol className="space-y-4">
            {ofDay.map((entry) => (
              <li key={entry.id} id={`${listId}-${entry.id}`} data-entry tabIndex={-1}>
                <EntryContent entry={entry} place={place} funnel={funnel} />
                {entry.type === "record" && entry.can_edit && !entry.proposal && (
                  <EntryActions
                    label={`${describe(entry, place, funnel).title}, ${nearDay(date)} ${localDateTime(entry.occurred_at).time}`}
                    onEdit={() => {
                      sheet.current += 1;
                      setEditing(entry);
                      setOpen(true);
                    }}
                    onRemove={(landingRef) => void remove(entry, landingRef)}
                  />
                )}
              </li>
            ))}
          </ol>
        </section>
      ))}
      <LoadMore query={query} listRef={listRef} rowSelector={rowSelector}>
        Carregar mais
      </LoadMore>
      {editing && (
        <ActivitySheet
          key={reloads}
          saved={editing}
          open={open}
          onOpenChange={(next) => {
            sheet.current += 1;
            setOpen(next);
          }}
          onSave={(activity) => onSave(editing.id, { ...activity, version: editing.version })}
          onReload={() => reload(editing.id)}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            const row = rowOf(editing.id);
            (row?.querySelector<HTMLElement>("[data-edit]") ?? headingRef.current)?.focus();
          }}
        />
      )}
    </div>
  );
}

function EntryContent({ entry, place, funnel }: { entry: TimelineEntry; place: TimelinePlace } & OfFunnel) {
  const { Icon, title, state, text } = describe(entry, place, funnel);
  const { time } = localDateTime(entry.occurred_at);
  return (
    <div className="flex gap-3">
      <Icon className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
      <div className="min-w-0 flex-1 space-y-1 text-sm">
        <p className="font-semibold wrap-anywhere">{title}</p>
        {state && <p>{state}</p>}
        <p className="text-muted-foreground wrap-anywhere">
          {entry.author ?? "Sistema"} ·{" "}
          <time dateTime={entry.occurred_at} className="tabular-nums">
            {time}
          </time>
        </p>
        {place === "contact" && entry.deal && (
          <p>
            <DealLink deal={entry.deal} />
          </p>
        )}
        {text && <p className="whitespace-pre-wrap wrap-anywhere">{text}</p>}
      </div>
    </div>
  );
}

function EntryActions({
  label,
  onEdit,
  onRemove,
}: {
  label: string;
  onEdit: () => void;
  onRemove: (landingRef: React.RefObject<HTMLElement | null>) => void;
}) {
  const landingRef = useRemovalLanding();
  return (
    <div className="mt-2 flex gap-2 pl-7 large-text:flex-wrap">
      <Button data-edit variant="outline" className="h-11 md:h-9" onClick={onEdit}>
        Editar<span className="sr-only">: {label}</span>
      </Button>
      <ConfirmDialog
        trigger={
          <Button variant="outline" className="h-11 md:h-9">
            Remover<span className="sr-only">: {label}</span>
          </Button>
        }
        title="Remover este registro?"
        description="Ele sai da linha do tempo. Não dá para desfazer."
        confirmLabel="Remover"
        onConfirm={() => onRemove(landingRef)}
        headingRef={landingRef}
      />
    </div>
  );
}
