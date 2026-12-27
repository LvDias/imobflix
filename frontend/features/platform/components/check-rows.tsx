import { useEffect, useRef } from "react";
import { Clock } from "lucide-react";
import { formatDay } from "@/components/shared/business-date";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { StatusBadge } from "@/components/shared/status-badge";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import type { CheckRow } from "../api/use-checks";
import { useArea } from "./area-context";
import { AreaLink, queuePath } from "./area-link";
import { creciOf, dayOf, lateBy, stateText, typeOf, waitingFor } from "./check-texts";

export type ListName = "conferir" | "de-novo" | "buscar";

function daysText(list: ListName, row: CheckRow) {
  if (list === "conferir" && row.asked_at) return `Pediu em ${formatDateTime(row.asked_at)} · ${waitingFor(row.asked_at)}`;
  if (list === "de-novo" && row.check_again_on) {
    return `Conferido em ${dayOf(row.decided_at)} · conferir em ${formatDay(row.check_again_on)}`;
  }
  return stateText(row);
}

function nameOf(list: ListName, row: CheckRow) {
  const about = `${row.full_name}, ${creciOf(row)}`;
  if (list === "conferir") return `${about}, pediu em ${dayOf(row.asked_at)}`;
  const late = list === "de-novo" && lateBy(row.check_again_on);
  const text = daysText(list, row);
  return [about, text.charAt(0).toLowerCase() + text.slice(1), late && late.toLowerCase()].filter(Boolean).join(", ");
}

export function CheckRows({ list, rows, isReading }: { list: ListName; rows: CheckRow[]; isReading: boolean }) {
  const { landing, setLanding } = useArea();
  const listRef = useRef<HTMLUListElement>(null);
  // After a decision. Without a next row, the title of the page has the focus already.
  useEffect(() => {
    if (!landing.isDue || isReading) return;
    listRef.current?.querySelector<HTMLElement>(`[data-check="${landing.next}"]`)?.focus();
    setLanding({ isDue: false });
  }, [landing, isReading, setLanding]);
  return (
    <Card className="gap-0 py-0">
      <ul ref={listRef} className="divide-y">
        {rows.map((row, index) => (
          <li key={row.user_id}>
            {row.is_own ? (
              <div className="space-y-2 p-4">
                <Row list={list} row={row} />
                <p className="text-sm">É o seu CRECI. Outra pessoa da equipe precisa conferir.</p>
              </div>
            ) : (
              <AreaLink
                href={`${queuePath}/${row.user_id}`}
                data-check={row.user_id}
                aria-label={nameOf(list, row)}
                className="block min-h-11 rounded-md p-4 hover:bg-accent"
                onClick={() =>
                  setLanding({ next: rows.slice(index + 1).find(({ is_own }) => !is_own)?.user_id, isDue: false })
                }
              >
                <Row list={list} row={row} />
              </AreaLink>
            )}
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Row({ list, row }: { list: ListName; row: CheckRow }) {
  const late = list === "de-novo" && lateBy(row.check_again_on);
  return (
    <div className="flex flex-col gap-1 md:flex-row md:items-start md:justify-between md:gap-4">
      <div className="min-w-0 space-y-1">
        <p className="font-semibold wrap-anywhere">{row.full_name}</p>
        <p className="text-sm wrap-anywhere">
          CRECI-{row.creci_state} <span className="font-mono">{row.creci_number}</span> · {typeOf(row.creci_type)}
        </p>
      </div>
      <div className="flex flex-col items-start gap-1 text-sm text-muted-foreground tabular-nums md:max-w-1/2 md:items-end md:text-right">
        <p>{daysText(list, row)}</p>
        {late && <StatusBadge status={{ label: late, icon: Clock, tone: "warning" }} />}
      </div>
    </div>
  );
}

export function LoadingChecks() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-2">
        <span className="sr-only">Carregando pedidos…</span>
        {Array.from({ length: 5 }, (_, row) => (
          <Skeleton key={row} className="h-20 w-full" />
        ))}
      </div>
    </Delayed>
  );
}
