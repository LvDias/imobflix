"use client";

import { cn } from "cn";
import Link from "next/link";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { EntryAmount, installmentText } from "../../shared/components/entry-amount";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { entryStatuses } from "../../shared/statuses";
import { shownDate } from "../../shared/periods";
import { EntrySheet } from "./entry-sheet";

type Props = { book: Book; entries: Entry[]; headingRef: HeadingRef };

// The invoice already says whether it is paid: only what is different from it has a badge.
const withStatus = (entries: Entry[]) => {
  const isPaidInPart = entries.some(({ status }) => status === "settled");
  return entries.filter(({ status }) => status === "cancelled" || (status === "pending" && isPaidInPart));
};

export function InvoiceEntries({
  isOpen,
  newEntryHref,
  entries,
  ...props
}: Props & { isOpen: boolean; newEntryHref: string }) {
  const wide = useMediaQuery("(min-width: 768px)");
  const newEntry = (
    <Button asChild variant="outline" className="h-11 md:h-9">
      <Link href={newEntryHref}>Lançar no cartão</Link>
    </Button>
  );
  if (entries.length === 0) {
    return (
      <div className="space-y-3 py-8 text-center text-sm">
        <p>
          Nenhuma compra nesta fatura. Lance as compras em Lançar no cartão.{" "}
          {isOpen && "Depois do fechamento, o botão Registrar pagamento aparece aqui. "}
          Se você já importou o pagamento como Gasto, não lance as compras de novo.
        </p>
        {newEntry}
      </div>
    );
  }
  return (
    <section aria-labelledby="fatura-lancamentos" className="space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <h3 id="fatura-lancamentos" className="text-base font-semibold">
          Lançamentos
        </h3>
        {newEntry}
      </div>
      {wide ? <EntryTable entries={entries} {...props} /> : <EntryRows entries={entries} {...props} />}
    </section>
  );
}

function EntryButton({ entry, ...props }: { entry: Entry } & React.ComponentProps<"button">) {
  return (
    <Button
      {...props}
      variant="link"
      className="h-auto min-h-11 max-w-full min-w-0 shrink justify-start px-0 py-1 text-left text-base wrap-anywhere whitespace-normal md:min-h-9 md:text-sm"
    >
      <span className={cn(entry.status === "cancelled" && "line-through")}>{entry.description}</span>
    </Button>
  );
}

function EntryRows({ entries, ...props }: Props) {
  const marked = withStatus(entries);
  return (
    <ul className="divide-y rounded-xl border bg-card">
      {entries.map((entry) => (
        <li key={entry.id} className="px-4 py-2">
          <div className="flex items-center justify-between gap-3 large-text:flex-wrap">
            <EntrySheet {...props} entry={entry} trigger={<EntryButton entry={entry} />} />
            <EntryAmount entry={entry} />
          </div>
          <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
            <p className="text-sm wrap-anywhere text-muted-foreground tabular-nums">
              {[shownDate(entry.date), entry.category.name, installmentText(entry)].filter(Boolean).join(" · ")}
            </p>
            {marked.includes(entry) && <StatusBadge status={entryStatuses[entry.status]} />}
          </div>
        </li>
      ))}
    </ul>
  );
}

function EntryTable({ entries, ...props }: Props) {
  const marked = withStatus(entries);
  const hasInstallments = entries.some(({ installment }) => installment);
  return (
    <div className="rounded-xl border bg-card">
      <Table>
        <TableCaption className="sr-only">Lançamentos da fatura</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="px-4">Data da compra</TableHead>
            <TableHead>Descrição</TableHead>
            <TableHead>Categoria</TableHead>
            {hasInstallments && <TableHead>Parcela</TableHead>}
            {marked.length > 0 && <TableHead>Situação</TableHead>}
            <TableHead className="px-4 text-right">Valor</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {entries.map((entry) => (
            <TableRow key={entry.id}>
              <TableCell className="px-4 tabular-nums">{shownDate(entry.date)}</TableCell>
              <TableCell className="whitespace-normal">
                <EntrySheet {...props} entry={entry} trigger={<EntryButton entry={entry} />} />
              </TableCell>
              <TableCell className="wrap-anywhere whitespace-normal">{entry.category.name}</TableCell>
              {hasInstallments && (
                <TableCell className="tabular-nums">
                  {installmentText(entry) ?? <span className="sr-only">Única</span>}
                </TableCell>
              )}
              {marked.length > 0 && (
                <TableCell>
                  {marked.includes(entry) ? (
                    <StatusBadge status={entryStatuses[entry.status]} />
                  ) : (
                    <span className="sr-only">{entryStatuses[entry.status].label}</span>
                  )}
                </TableCell>
              )}
              <TableCell className="px-4 text-right">
                <EntryAmount entry={entry} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
