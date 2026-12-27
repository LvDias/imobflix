"use client";

import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDateTime } from "@/components/shared/date-time";
import { actionLabel, channelLabel, entityLabel, hasChanges, shortId, type AuditRecord } from "./format";

export function AuditList({ records, caption }: { records: AuditRecord[]; caption: string }) {
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const toggle = (id: string) =>
    setExpanded((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  return (
    <>
      <Card className="hidden py-0 md:block">
        <div className="overflow-x-auto">
          <Table>
            <TableCaption className="sr-only">{caption}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead>Data</TableHead>
                <TableHead>Autor</TableHead>
                <TableHead>Canal</TableHead>
                <TableHead>Ação</TableHead>
                <TableHead>Entidade</TableHead>
                <TableHead>ID</TableHead>
                <TableHead>
                  <span className="sr-only">Alterações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {records.map((r) => {
                const open = expanded.has(r.id);
                const panelId = `alteracoes-${r.id}`;
                return [
                  <TableRow key={r.id} className="h-10">
                    <TableCell>
                      <RecordDate iso={r.occurred_at} />
                    </TableCell>
                    <TableCell>
                      <Author record={r} />
                    </TableCell>
                    <TableCell>
                      <Badge variant="secondary">{channelLabel(r.channel)}</Badge>
                    </TableCell>
                    <TableCell>{actionLabel(r.action, r.changes, r.entity)}</TableCell>
                    <TableCell>{entityLabel(r.entity)}</TableCell>
                    <TableCell>
                      <ShortId id={r.entity_id} />
                    </TableCell>
                    <TableCell className="text-right">
                      <ChangesToggle record={r} open={open} panelId={panelId} onToggle={() => toggle(r.id)} />
                    </TableCell>
                  </TableRow>,
                  open && (
                    <TableRow key={`${r.id}-changes`} className="hover:bg-transparent">
                      <TableCell colSpan={7} className="whitespace-normal">
                        <ChangesPanel id={panelId} changes={r.changes} />
                      </TableCell>
                    </TableRow>
                  ),
                ];
              })}
            </TableBody>
          </Table>
        </div>
      </Card>

      <ul className="flex flex-col gap-3 md:hidden">
        {records.map((r) => {
          const open = expanded.has(r.id);
          const panelId = `alteracoes-${r.id}-m`;
          return (
            <li key={r.id}>
              <Card className="gap-2 p-4">
                <div className="flex items-start justify-between gap-2">
                  <p className="font-semibold break-all">
                    {actionLabel(r.action, r.changes, r.entity)} · {entityLabel(r.entity)}
                  </p>
                  <Badge variant="secondary">{channelLabel(r.channel)}</Badge>
                </div>
                <p className="text-sm text-muted-foreground">
                  <RecordDate iso={r.occurred_at} /> · <Author record={r} />
                </p>
                <ChangesToggle
                  record={r}
                  open={open}
                  panelId={panelId}
                  onToggle={() => toggle(r.id)}
                  className="h-11 w-full"
                />
                {open && (
                  <div id={panelId} className="space-y-2">
                    <p className="text-xs">
                      ID <ShortId id={r.entity_id} />
                    </p>
                    <ChangesPanel changes={r.changes} />
                  </div>
                )}
              </Card>
            </li>
          );
        })}
      </ul>
    </>
  );
}

function RecordDate({ iso }: { iso: string }) {
  return (
    <time dateTime={iso} className="tabular-nums">
      {formatDateTime(iso)}
    </time>
  );
}

function Author({ record }: { record: AuditRecord }) {
  if (record.channel === "system") return <>Sistema</>;
  return (
    <span className="font-mono" title={record.actor_id}>
      {shortId(record.actor_id)}
    </span>
  );
}

function ShortId({ id }: { id: string }) {
  return (
    <span className="font-mono text-xs" title={id}>
      {shortId(id)}
    </span>
  );
}

function ChangesToggle({
  record,
  open,
  panelId,
  onToggle,
  className,
}: {
  record: AuditRecord;
  open: boolean;
  panelId: string;
  onToggle: () => void;
  className?: string;
}) {
  if (!hasChanges(record.changes)) return <span className="text-sm text-muted-foreground">Sem detalhes</span>;
  const verb = open ? "Ocultar alterações" : "Ver alterações";
  return (
    <Button
      variant="ghost"
      className={className}
      aria-expanded={open}
      aria-controls={panelId}
      aria-label={`${verb} de ${actionLabel(record.action, record.changes, record.entity)} ${entityLabel(record.entity)} em ${formatDateTime(record.occurred_at)}`}
      onClick={onToggle}
    >
      {verb}
    </Button>
  );
}

function ChangesPanel({ id, changes }: { id?: string; changes: unknown }) {
  return (
    <pre id={id} className="rounded-md bg-muted p-3 font-mono text-xs break-all whitespace-pre-wrap">
      {JSON.stringify(changes, null, 2)}
    </pre>
  );
}
